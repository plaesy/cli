//! Standalone admin onboarding surface. Deliberately does not collect passwords or tokens.
use crate::adapter::http::web::{
    authorized_json_get, authorized_json_mutation, decode_org_list, tenancy_add_org_member_request,
    tenancy_assign_workspace_role_request, tenancy_create_org_request,
    tenancy_create_project_request, tenancy_create_workspace_request, tenancy_define_role_request,
    tenancy_list_orgs_path, OrgSummary,
};
use dioxus::prelude::*;
use serde_json::json;

const STYLE: &str = r#"
:root{font-family:Inter,ui-sans-serif,system-ui,-apple-system,sans-serif;color:#17211d;background:#f5f7f4;font-synthesis:none}
*{box-sizing:border-box}body{margin:0}.admin-shell{min-height:100vh}.topbar{height:68px;display:flex;align-items:center;padding:0 max(28px,calc((100vw - 1120px)/2));gap:12px;background:#fff;border-bottom:1px solid #e4e9e5}.brand-mark{display:inline-grid;place-items:center;width:28px;height:28px;border-radius:9px;background:#177758;color:white;font-size:14px;font-weight:800}.brand{font-weight:700;letter-spacing:-.02em}.top-label{margin-left:auto;color:#637069;font-size:13px}.content{max-width:1120px;margin:54px auto;padding:0 28px}.eyebrow{color:#167451;text-transform:uppercase;font-size:11px;font-weight:800;letter-spacing:.12em}.heading{font-size:36px;line-height:1.1;letter-spacing:-.045em;margin:12px 0}.lead{max-width:680px;color:#56625c;line-height:1.65}.status{display:flex;gap:14px;align-items:flex-start;padding:20px 22px;margin:30px 0 22px;border:1px solid #ead8ad;border-radius:14px;background:#fffaf0}.status-icon{display:grid;place-items:center;flex:0 0 30px;height:30px;border-radius:50%;background:#f3dfae;color:#664812;font-weight:800}.status h2{font-size:16px;margin:1px 0 6px}.status p{margin:0;color:#695d43;line-height:1.55}.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}.card{background:#fff;border:1px solid #e2e8e3;border-radius:14px;padding:20px}.card h3{font-size:15px;margin:0 0 10px}.card p{font-size:13px;color:#68746d;line-height:1.55;margin:0}.badge{display:inline-block;font-size:10px;text-transform:uppercase;letter-spacing:.08em;font-weight:800;padding:5px 8px;border-radius:20px;background:#e8f4ed;color:#206748;margin-bottom:12px}.badge.pending{background:#f0f1ef;color:#626b65}.phases{margin:34px 0 0;padding:22px 24px;background:#eef3ef;border-radius:14px}.phases h2{font-size:15px;margin:0 0 12px}.phases ol{padding-left:20px;margin:0;color:#526059;line-height:1.8;font-size:13px}.foot{margin:22px 0;color:#87918b;font-size:12px}@media(max-width:700px){.content{margin:34px auto;padding:0 18px}.heading{font-size:29px}.grid{grid-template-columns:1fr}.topbar{padding:0 18px}}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdminReadiness {
    OidcSessionMissing,
    AccountCreationDelegated,
    TenantReadsUnavailable,
    TasksUnavailable,
}

fn readiness() -> [AdminReadiness; 4] {
    [
        AdminReadiness::OidcSessionMissing,
        AdminReadiness::AccountCreationDelegated,
        AdminReadiness::TenantReadsUnavailable,
        AdminReadiness::TasksUnavailable,
    ]
}

#[cfg(test)]
#[test]
fn onboarding_state_never_claims_login_or_task_api_is_available() {
    let states = readiness();
    assert_eq!(states[0], AdminReadiness::OidcSessionMissing);
    assert_eq!(states[1], AdminReadiness::AccountCreationDelegated);
    assert_eq!(states[2], AdminReadiness::TenantReadsUnavailable);
    assert_eq!(states[3], AdminReadiness::TasksUnavailable);
}

pub fn run() {
    dioxus::launch(AdminApp);
}

#[derive(Clone, Copy)]
struct AdminApiConfig {
    base_url: &'static str,
}

fn api_config() -> Option<AdminApiConfig> {
    option_env!("PLAESY_ADMIN_API_BASE_URL")
        .filter(|value| !value.trim().is_empty())
        .map(|base_url| AdminApiConfig { base_url })
}

#[component]
fn AdminApp() -> Element {
    let readiness = readiness();
    let auth_ready = readiness[0] != AdminReadiness::OidcSessionMissing;
    let api = api_config();
    let token = use_signal(|| None::<String>);
    let mut org_id = use_signal(String::new);
    let mut admin_id = use_signal(String::new);
    let mut member_org = use_signal(String::new);
    let mut member_user = use_signal(String::new);
    let mut member_role = use_signal(|| "member".to_owned());
    let mut workspace = use_signal(String::new);
    let mut workspace_org = use_signal(String::new);
    let mut project_id = use_signal(String::new);
    let mut project_workspace = use_signal(String::new);
    let mut role_name = use_signal(String::new);
    let mut role_default = use_signal(|| "view".to_owned());
    let mut assign_user = use_signal(String::new);
    let mut assign_role = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut result = use_signal(|| None::<String>);
    let mut error = use_signal(|| None::<String>);
    // `None` means "not loaded". It is never filled with placeholder rows.
    let mut orgs = use_signal(|| None::<Vec<OrgSummary>>);
    let mut orgs_error = use_signal(|| None::<String>);
    rsx! {
        style { {STYLE} }
        div { class: "admin-shell",
            header { class: "topbar",
                span { class: "brand-mark", "P" }
                span { class: "brand", "Plaesy" }
                span { class: "top-label", "Admin onboarding" }
            }
            main { class: "content",
                span { class: "eyebrow", "Platform administration" }
                h1 { class: "heading", "Set up your Plaesy workspace" }
                p { class: "lead", "Sign-in and account creation are delegated to your configured OpenID Connect identity provider. Plaesy does not collect or store passwords. This deployment is not ready to authenticate an administrator yet." }
                section { class: "status", role: "status",
                    span { class: "status-icon", "!" }
                    div {
                        h2 { if auth_ready { "Identity provider configured" } else { "Identity provider configuration required" } }
                        p { "The server currently verifies externally issued access tokens, but this web client has no OIDC authorization callback, PKCE exchange, or session/logout endpoint. No login action is shown until that secure integration is configured." }
                    }
                }
                section { class: "grid", "aria-label": "Admin capabilities and API status",
                    article { class: "card",
                        span { class: "badge pending", "Operator setup" }
                        h3 { "First super-admin" }
                        p { "ADR 0012 requires a one-time local/operator bootstrap. The authenticated bootstrap mutation exists, but there is no safe browser endpoint to report bootstrap readiness. Do not expose public self-claim." }
                    }
                    article { class: "card",
                        span { class: "badge", "Mutation API exists" }
                        h3 { "Organization, members, workspaces and projects" }
                        p { "The server has authenticated, authorization-checked write routes for tenant creation, membership, workspace roles and project roles. Organization is the tenant boundary; hierarchy is organization → workspace → project." }
                    }
                    article { class: "card",
                        span { class: "badge pending", "Partial read API" }
                        h3 { "Tenant overview" }
                        p { "The organization list is served by an authenticated read route. Members, workspaces and projects have no read endpoints yet, so their screens show no data." }
                    }
                    article { class: "card",
                        span { class: "badge pending", "API missing" }
                        h3 { "Task management" }
                        p { "Tenant-scoped task storage and CRUD/list routes are not implemented in this server. Task UI is intentionally unavailable rather than backed by mock data." }
                    }
                }
                section { class: "phases",
                    h2 { "Implementation sequence" }
                    ol {
                        li { "Configure standards-based OIDC authorization-code + PKCE and a secure app session; keep account creation at the IdP." }
                        li { "Expose local bootstrap readiness and one-time super-admin initialization; add authorized tenant read APIs." }
                        li { "Connect tenant, member, role and project workflows to live API data, then implement tenant-scoped tasks and session logout/revocation." }
                    }
                }
                section { class: "admin-actions", h2 { "Organizations" }
                    p { "Lists only the organizations this account may see, from the server. Without a signed-in session nothing is loaded." }
                    button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                        let Some(config) = api else { orgs_error.set(Some("Admin API URL is not configured.".into())); return; };
                        busy.set(true); orgs_error.set(None);
                        spawn(async move {
                            let path = tenancy_list_orgs_path();
                            match authorized_json_get(config.base_url, path, token().as_deref().unwrap_or_default()).await {
                                Ok(value) => match decode_org_list(&value) {
                                    Ok(list) => orgs.set(Some(list)),
                                    Err(problem) => orgs_error.set(Some(problem.to_string())),
                                },
                                Err(problem) => orgs_error.set(Some(problem.to_string())),
                            }
                            busy.set(false);
                        });
                    }, if busy() { "Loading…" } else { "Load organizations" } }
                    if let Some(message) = orgs_error() {
                        p { role: "alert", "{message}" }
                    }
                    match orgs() {
                        None => rsx! { p { "Not loaded. Sign in to list organizations." } },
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
                                    }
                                }
                            }
                        },
                    }
                }
                section { class: "admin-actions", h2 { "Tenant administration" }
                    p { "Creates and role changes use existing authorization-checked API routes. OIDC session establishment remains unavailable; actions stay disabled until host integration supplies authenticated session." }
                    div { class: "admin-form",
                        h3 { "Create organization" }
                        label { "Organization ID", input { value: "{org_id}", oninput: move |event| org_id.set(event.value()) } }
                        label { "Initial admin user ID", input { value: "{admin_id}", oninput: move |event| admin_id.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let request = tenancy_create_org_request(&org_id(), &admin_id());
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Organization created.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Create organization" } }
                    }
                    div { class: "admin-form",
                        h3 { "Add organization member" }
                        label { "Organization ID", input { value: "{member_org}", oninput: move |event| member_org.set(event.value()) } }
                        label { "User ID", input { value: "{member_user}", oninput: move |event| member_user.set(event.value()) } }
                        label { "Organization role", select { value: "{member_role}", oninput: move |event| member_role.set(event.value()), option { value: "member", "member" }, option { value: "admin", "admin" } } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let request = tenancy_add_org_member_request(&member_org(), &member_user(), &member_role());
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Organization member added.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Add member" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create workspace" }
                        label { "Workspace ID", input { value: "{workspace}", oninput: move |event| workspace.set(event.value()) } }
                        label { "Organization ID", input { value: "{workspace_org}", oninput: move |event| workspace_org.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let request = tenancy_create_workspace_request(&workspace(), &workspace_org());
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Workspace created.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Create workspace" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create project" }
                        label { "Project ID", input { value: "{project_id}", oninput: move |event| project_id.set(event.value()) } }
                        label { "Workspace ID", input { value: "{project_workspace}", oninput: move |event| project_workspace.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let request = tenancy_create_project_request(&project_id(), &project_workspace());
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Project created.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Create project" } }
                    }
                    div { class: "admin-form",
                        h3 { "Define and assign workspace role" }
                        label { "Workspace ID", input { value: "{workspace}", oninput: move |event| workspace.set(event.value()) } }
                        label { "Role name", input { value: "{role_name}", oninput: move |event| role_name.set(event.value()) } }
                        label { "Default access", select { value: "{role_default}", oninput: move |event| role_default.set(event.value()), option { value: "none", "none" }, option { value: "view", "view" }, option { value: "edit", "edit" }, option { value: "full", "full" } } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let definition = json!({"default": role_default(), "overrides": {}});
                            let request = tenancy_define_role_request(&workspace(), &role_name(), definition);
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Workspace role defined.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Define role" } }
                        label { "User ID to assign", input { value: "{assign_user}", oninput: move |event| assign_user.set(event.value()) } }
                        label { "Role name to assign", input { value: "{assign_role}", oninput: move |event| assign_role.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || busy(), onclick: move |_| {
                            let Some(config) = api else { error.set(Some("Admin API URL is not configured.".into())); return; };
                            let request = tenancy_assign_workspace_role_request(&workspace(), &assign_user(), &assign_role());
                            busy.set(true); error.set(None); result.set(None);
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => result.set(Some("Workspace role assigned.".into())),
                                    Err(problem) => error.set(Some(problem.to_string())),
                                }
                                busy.set(false);
                            });
                        }, if busy() { "Saving…" } else { "Assign role" } }
                    }
                    if let Some(message) = result() { p { role: "status", "{message}" } }
                    if let Some(message) = error() { p { role: "alert", "{message}" } }
                }
                p { class: "foot", "No passwords, fake identities, or tenant data are synthesized. Membership and role changes require the real server authorization checks." }
            }
        }
    }
}
