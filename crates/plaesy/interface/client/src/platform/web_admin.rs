//! Standalone admin page. Sign-in runs through the server's BFF (`/auth/*`). The browser keeps only
//! the HttpOnly session cookie; the CSRF token lives in memory. No password or access token is
//! handled here.
use crate::adapter::http::web::{
    bff_get, bff_logout, bff_mutation, bff_session, decode_member_list, decode_org_list,
    tenancy_add_org_member_request, tenancy_assign_workspace_role_request,
    tenancy_create_org_request, tenancy_create_project_request, tenancy_create_workspace_request,
    tenancy_define_role_request, tenancy_list_org_members_path, tenancy_list_orgs_path, FetchError,
    OrgMember, OrgSummary, SessionInfo,
};
use crate::adapter::http::Request;
use crate::features::admin::{action_block_reason, FormStatus, FORM_STYLE, ORGS_NOT_LOADED};
use crate::ui::palette::PALETTE;
use dioxus::prelude::*;
use serde_json::json;

const STYLE: &str = r#"
:root{font-family:Inter,ui-sans-serif,system-ui,-apple-system,sans-serif;color:#1f2a24;background:#f4f6f5;font-size:14px;font-synthesis:none}
*{box-sizing:border-box}body{margin:0}.admin-shell{min-height:100vh}.topbar{height:56px;display:flex;align-items:center;padding:0 max(24px,calc((100vw - 1200px)/2));gap:12px;background:#fff;border-bottom:1px solid #dfe5e1}.brand-mark{display:inline-grid;place-items:center;width:26px;height:26px;border-radius:7px;background:#14694f;color:#fff;font-size:13px;font-weight:800}.brand{font-weight:700;letter-spacing:-.01em}.top-label{margin-left:auto;color:#55635c;font-size:13px}.content{max-width:1200px;margin:28px auto;padding:0 24px}.eyebrow{color:#14694f;text-transform:uppercase;font-size:11px;font-weight:700;letter-spacing:.08em}.heading{font-size:24px;line-height:1.2;letter-spacing:-.02em;margin:6px 0 4px}.lead{max-width:720px;color:#4b5852;line-height:1.5;margin:0}.status{display:flex;gap:12px;align-items:flex-start;padding:14px 16px;margin:18px 0 14px;border:1px solid #dfe5e1;border-radius:10px;background:#fff}.status h2{font-size:15px;margin:0 0 4px}.status p{margin:0;color:#4b5852;line-height:1.5}.signin{display:inline-flex;align-items:center;min-height:44px;margin-top:8px;padding:0 16px;border-radius:8px;background:#14694f;color:#fff;font-weight:600;text-decoration:none;transition:background-color 150ms ease}.signin:hover{background:#0f5a42}.admin-actions{margin-top:14px;padding:14px 16px;background:#fff;border:1px solid #dfe5e1;border-radius:10px}.admin-actions h2{font-size:15px;margin:0 0 6px}.admin-actions p{color:#4b5852;font-size:13px;line-height:1.5;margin:0 0 8px}.foot{margin:16px 0;color:#6b7770;font-size:12px}button{cursor:pointer}button:hover:not(:disabled){filter:brightness(.94)}a:focus-visible,button:focus-visible,input:focus-visible,select:focus-visible{outline:3px solid #2563eb;outline-offset:2px}@media(max-width:700px){.content{margin:20px auto;padding:0 16px}.heading{font-size:21px}.topbar{padding:0 16px}}@media(prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important}}
"#;

pub fn run() {
    dioxus::launch(AdminApp);
}

/// What the page knows about the browser's session.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Session {
    /// The session probe has not answered yet.
    Checking,
    /// `GET /auth/session` answered `401`: no session.
    SignedOut,
    /// Sign-in is disabled on this server (`503`), or the probe failed. The text is shown as is.
    Unavailable(String),
    /// A live session with the CSRF token for this page.
    SignedIn(SessionInfo),
}

impl Session {
    fn signed_in(&self) -> bool {
        matches!(self, Session::SignedIn(_))
    }
}

async fn read_session() -> Session {
    match bff_session().await {
        Ok(info) => Session::SignedIn(info),
        Err(FetchError::HttpStatus { status: 401, .. }) => Session::SignedOut,
        Err(FetchError::HttpStatus { status: 503, .. }) => Session::Unavailable(
            "Sign-in is not configured on this server. Ask the operator to set the sign-in settings."
                .to_owned(),
        ),
        Err(problem) => Session::Unavailable(problem.to_string()),
    }
}

/// Loads the organizations this account can see. Reads need only the session cookie.
fn load_orgs(mut orgs: Signal<Option<Vec<OrgSummary>>>, mut load: Signal<FormStatus>) {
    load.write().start();
    spawn(async move {
        let outcome = match bff_get(tenancy_list_orgs_path()).await {
            Ok(value) => decode_org_list(&value).map_err(|problem| problem.to_string()),
            Err(problem) => Err(problem.to_string()),
        };
        match outcome {
            Ok(list) => {
                orgs.set(Some(list));
                load.write().done();
            }
            Err(problem) => load.write().fail(problem),
        }
    });
}

/// Loads the members of one organization.
fn load_members(
    org_id: String,
    mut members: Signal<Option<(String, Vec<OrgMember>)>>,
    mut load: Signal<FormStatus>,
) {
    load.write().start();
    spawn(async move {
        let path = tenancy_list_org_members_path(&org_id);
        let outcome = match bff_get(&path).await {
            Ok(value) => decode_member_list(&value).map_err(|problem| problem.to_string()),
            Err(problem) => Err(problem.to_string()),
        };
        match outcome {
            Ok(list) => {
                members.set(Some((org_id, list)));
                load.write().done();
            }
            Err(problem) => load.write().fail(problem),
        }
    });
}

/// Sends one tenancy mutation for one form. The CSRF token comes from the signed-in session.
fn submit(session: Session, request: Request, mut status: Signal<FormStatus>, done: &'static str) {
    let Session::SignedIn(info) = session else {
        status.write().fail("Sign in before submitting this form.");
        return;
    };
    status.write().start();
    spawn(async move {
        match bff_mutation(&request, &info.csrf).await {
            Ok(_) => status.write().succeed(done),
            Err(problem) => status.write().fail(problem.to_string()),
        }
    });
}

#[component]
fn AdminApp() -> Element {
    let mut session = use_signal(|| Session::Checking);
    let mut orgs = use_signal(|| None::<Vec<OrgSummary>>);
    let orgs_load = use_signal(FormStatus::default);
    // Member list of one organization: (organization id, members). `None` is "not loaded".
    let members = use_signal(|| None::<(String, Vec<OrgMember>)>);
    let members_load = use_signal(FormStatus::default);
    let sign_out_status = use_signal(FormStatus::default);

    let mut org_id = use_signal(String::new);
    let mut admin_id = use_signal(String::new);
    let mut member_org = use_signal(String::new);
    let mut member_user = use_signal(String::new);
    let mut member_role = use_signal(|| "member".to_owned());
    let mut workspace = use_signal(String::new);
    let mut workspace_org = use_signal(String::new);
    let mut project_id = use_signal(String::new);
    let mut project_workspace = use_signal(String::new);
    let mut role_workspace = use_signal(String::new);
    let mut role_name = use_signal(String::new);
    let mut role_default = use_signal(|| "view".to_owned());
    let mut assign_user = use_signal(String::new);
    let mut assign_role = use_signal(String::new);
    // Each form has its own busy flag, result, and error.
    let create_org_status = use_signal(FormStatus::default);
    let add_member_status = use_signal(FormStatus::default);
    let create_workspace_status = use_signal(FormStatus::default);
    let create_project_status = use_signal(FormStatus::default);
    let define_role_status = use_signal(FormStatus::default);
    let assign_role_status = use_signal(FormStatus::default);

    // Probe the session once after the page loads (also after the sign-in redirect back to "/").
    use_effect(move || {
        spawn(async move {
            let next = read_session().await;
            session.set(next);
        });
    });

    // Once a session exists, load the organizations it can see.
    use_effect(move || {
        if session().signed_in() {
            load_orgs(orgs, orgs_load);
        }
    });

    let current = session();
    let signed_in = current.signed_in();
    let block_reason = action_block_reason(signed_in);

    rsx! {
        style { {PALETTE} {STYLE} {FORM_STYLE} }
        div { class: "admin-shell",
            header { class: "topbar",
                span { class: "brand-mark", "P" }
                span { class: "brand", "Plaesy" }
                span { class: "top-label", "Admin" }
            }
            main { class: "content",
                span { class: "eyebrow", "Platform administration" }
                h1 { class: "heading", "Tenant administration" }
                p { class: "lead", "Manage organizations, members, workspaces and roles through the server's authenticated API. Sign in with your identity provider to continue." }

                section { class: "status", role: "status",
                    div {
                        match current.clone() {
                            Session::Checking => rsx! {
                                h2 { "Checking your session" }
                                p { "Looking for a signed-in session on this server." }
                            },
                            Session::SignedOut => rsx! {
                                h2 { "Not signed in" }
                                p { "Sign in with your organization's identity provider to manage tenants." }
                                a { class: "signin", href: "/auth/login", "Sign in" }
                            },
                            Session::Unavailable(problem) => rsx! {
                                h2 { "Sign-in is unavailable" }
                                p { "{problem}" }
                            },
                            Session::SignedIn(info) => {
                                let csrf = info.csrf.clone();
                                rsx! {
                                    h2 { "Signed in as {info.user}" }
                                    p { "Your session is kept in an HttpOnly cookie set by this server. This page never receives the access token." }
                                    button { disabled: sign_out_status().busy, onclick: move |_| {
                                        let csrf = csrf.clone();
                                        let mut status = sign_out_status;
                                        status.write().start();
                                        spawn(async move {
                                            match bff_logout(&csrf).await {
                                                Ok(()) => {
                                                    session.set(Session::SignedOut);
                                                    orgs.set(None);
                                                    let mut members = members;
                                                    members.set(None);
                                                    status.write().done();
                                                }
                                                Err(problem) => status.write().fail(problem.to_string()),
                                            }
                                        });
                                    }, if sign_out_status().busy { "Signing out…" } else { "Sign out" } }
                                    if let Some(message) = sign_out_status().error {
                                        p { role: "alert", "{message}" }
                                    }
                                }
                            }
                        }
                    }
                }

                section { class: "admin-actions", "aria-label": "Organizations",
                    h2 { "Organizations" }
                    p { "Lists only the organizations this account may see." }
                    if let Some(reason) = block_reason {
                        p { class: "action-reason", {reason} }
                    }
                    button { disabled: !signed_in || orgs_load().busy, onclick: move |_| load_orgs(orgs, orgs_load), if orgs_load().busy { "Loading…" } else { "Reload organizations" } }
                    if let Some(message) = orgs_load().error {
                        p { role: "alert", "{message}" }
                    }
                    match orgs() {
                        None => rsx! { p { {ORGS_NOT_LOADED} } },
                        Some(list) if list.is_empty() => rsx! { p { "No organizations are visible to this account." } },
                        Some(list) => rsx! {
                            ul { "aria-label": "Organizations",
                                for org in list {
                                    li { key: "{org.id}",
                                        strong { "{org.id}" }
                                        span { " · role: " }
                                        span { { org.your_role.clone().unwrap_or_else(|| "super admin (not a member)".to_owned()) } }
                                        ul {
                                            for (feature, status) in org.features.iter() {
                                                li { key: "{feature}", "{feature}: {status}" }
                                            }
                                        }
                                        button { disabled: !signed_in || members_load().busy, onclick: {
                                            let org_id = org.id.clone();
                                            move |_| load_members(org_id.clone(), members, members_load)
                                        }, "Show members" }
                                    }
                                }
                            }
                        },
                    }
                    if let Some(message) = members_load().error {
                        p { role: "alert", "{message}" }
                    }
                    if let Some((org_name, list)) = members() {
                        h2 { "Members of {org_name}" }
                        ul { "aria-label": "Members",
                            for member in list {
                                li { key: "{member.user}", "{member.user} · {member.role}" }
                            }
                        }
                    }
                }

                section { class: "admin-actions", h2 { "Create and assign" }
                    p { "Each form submits through the server, which checks authorization for every change." }
                    if let Some(reason) = block_reason {
                        p { class: "action-reason", {reason} }
                    }
                    div { class: "admin-form",
                        h3 { "Create organization" }
                        label { "Organization ID", input { value: "{org_id}", oninput: move |event| org_id.set(event.value()) } }
                        label { "Initial admin user ID", input { value: "{admin_id}", oninput: move |event| admin_id.set(event.value()) } }
                        button { disabled: !signed_in || create_org_status().busy, onclick: move |_| {
                            let request = tenancy_create_org_request(&org_id(), &admin_id());
                            submit(session(), request, create_org_status, "Organization created.");
                        }, if create_org_status().busy { "Saving…" } else { "Create organization" } }
                        if let Some(message) = create_org_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_org_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Add organization member" }
                        label { "Organization ID", input { value: "{member_org}", oninput: move |event| member_org.set(event.value()) } }
                        label { "User ID", input { value: "{member_user}", oninput: move |event| member_user.set(event.value()) } }
                        label { "Organization role", select { value: "{member_role}", oninput: move |event| member_role.set(event.value()), option { value: "member", "member" }, option { value: "admin", "admin" } } }
                        button { disabled: !signed_in || add_member_status().busy, onclick: move |_| {
                            let request = tenancy_add_org_member_request(&member_org(), &member_user(), &member_role());
                            submit(session(), request, add_member_status, "Organization member added.");
                        }, if add_member_status().busy { "Saving…" } else { "Add member" } }
                        if let Some(message) = add_member_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = add_member_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create workspace" }
                        label { "Workspace ID", input { value: "{workspace}", oninput: move |event| workspace.set(event.value()) } }
                        label { "Organization ID", input { value: "{workspace_org}", oninput: move |event| workspace_org.set(event.value()) } }
                        button { disabled: !signed_in || create_workspace_status().busy, onclick: move |_| {
                            let request = tenancy_create_workspace_request(&workspace(), &workspace_org());
                            submit(session(), request, create_workspace_status, "Workspace created.");
                        }, if create_workspace_status().busy { "Saving…" } else { "Create workspace" } }
                        if let Some(message) = create_workspace_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_workspace_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create project" }
                        label { "Project ID", input { value: "{project_id}", oninput: move |event| project_id.set(event.value()) } }
                        label { "Workspace ID", input { value: "{project_workspace}", oninput: move |event| project_workspace.set(event.value()) } }
                        button { disabled: !signed_in || create_project_status().busy, onclick: move |_| {
                            let request = tenancy_create_project_request(&project_id(), &project_workspace());
                            submit(session(), request, create_project_status, "Project created.");
                        }, if create_project_status().busy { "Saving…" } else { "Create project" } }
                        if let Some(message) = create_project_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_project_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Define workspace role" }
                        label { "Workspace ID", input { value: "{role_workspace}", oninput: move |event| role_workspace.set(event.value()) } }
                        label { "Role name", input { value: "{role_name}", oninput: move |event| role_name.set(event.value()) } }
                        label { "Default access", select { value: "{role_default}", oninput: move |event| role_default.set(event.value()), option { value: "none", "none" }, option { value: "view", "view" }, option { value: "edit", "edit" }, option { value: "full", "full" } } }
                        button { disabled: !signed_in || define_role_status().busy, onclick: move |_| {
                            let definition = json!({"default": role_default(), "overrides": {}});
                            let request = tenancy_define_role_request(&role_workspace(), &role_name(), definition);
                            submit(session(), request, define_role_status, "Workspace role defined.");
                        }, if define_role_status().busy { "Saving…" } else { "Define role" } }
                        if let Some(message) = define_role_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = define_role_status().error { p { role: "alert", "{message}" } }
                        label { "User ID to assign", input { value: "{assign_user}", oninput: move |event| assign_user.set(event.value()) } }
                        label { "Role name to assign", input { value: "{assign_role}", oninput: move |event| assign_role.set(event.value()) } }
                        button { disabled: !signed_in || assign_role_status().busy, onclick: move |_| {
                            let request = tenancy_assign_workspace_role_request(&role_workspace(), &assign_user(), &assign_role());
                            submit(session(), request, assign_role_status, "Workspace role assigned.");
                        }, if assign_role_status().busy { "Saving…" } else { "Assign role" } }
                        if let Some(message) = assign_role_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = assign_role_status().error { p { role: "alert", "{message}" } }
                    }
                }
                p { class: "foot", "No passwords, access tokens, or tenant data are stored in this page. Every change is checked by the server's authorization rules." }
            }
        }
    }
}
