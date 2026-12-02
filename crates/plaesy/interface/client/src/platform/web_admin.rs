//! Standalone admin onboarding surface. Deliberately does not collect passwords or tokens.
use crate::adapter::http::web::{
    authorized_json_get, authorized_json_mutation, decode_member_list, decode_org_list,
    tenancy_add_org_member_request, tenancy_assign_workspace_role_request,
    tenancy_create_org_request, tenancy_create_project_request, tenancy_create_workspace_request,
    tenancy_define_role_request, tenancy_list_org_members_path, tenancy_list_orgs_path, OrgMember,
    OrgSummary,
};
use crate::features::admin::{
    action_block_reason, api_missing_notice, FormStatus, FORM_STYLE, ORGS_NOT_LOADED,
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

/// OIDC settings read at build time. They are checked here, but no login flow uses them yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcSettings {
    pub issuer: String,
    pub client_id: String,
    pub redirect_uri: String,
}

/// Result of checking the OIDC settings. It never signals sign-in success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OidcSetup {
    /// No OIDC setting was provided.
    Missing,
    /// At least one setting is missing or malformed. The message names the setting.
    Invalid(String),
    /// Every setting is well formed. Sign-in is still not implemented.
    Valid(OidcSettings),
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Checks an absolute URL: `https` (or `http` for loopback only), a host, and no user info, query,
/// or fragment.
fn check_endpoint_url(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return Err(format!("{name} must be a URL without spaces"));
    }
    if value.contains('#') || value.contains('?') {
        return Err(format!("{name} must not contain a query or fragment"));
    }
    let (scheme, rest) = value
        .split_once("://")
        .ok_or_else(|| format!("{name} must be an absolute URL"))?;
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(format!("{name} must have a host and no user info"));
    }
    let host = match authority.strip_prefix('[') {
        Some(inner) => inner
            .find(']')
            .map_or(authority, |end| &authority[..end + 2]),
        None => authority.split(':').next().unwrap_or(""),
    };
    match scheme {
        "https" => Ok(()),
        "http" if is_loopback_host(host) => Ok(()),
        _ => Err(format!(
            "{name} must use https (http is allowed only for localhost)"
        )),
    }
}

/// Checks the three OIDC settings. Nothing set means `Missing`; any partial or malformed setting
/// means `Invalid`, so a misconfigured deployment cannot look ready.
pub fn validate_oidc_settings(
    issuer: Option<&str>,
    client_id: Option<&str>,
    redirect_uri: Option<&str>,
) -> OidcSetup {
    if issuer.is_none() && client_id.is_none() && redirect_uri.is_none() {
        return OidcSetup::Missing;
    }
    let Some(issuer) = issuer else {
        return OidcSetup::Invalid("PLAESY_ADMIN_OIDC_ISSUER is not set".to_owned());
    };
    let Some(client_id) = client_id else {
        return OidcSetup::Invalid("PLAESY_ADMIN_OIDC_CLIENT_ID is not set".to_owned());
    };
    let Some(redirect_uri) = redirect_uri else {
        return OidcSetup::Invalid("PLAESY_ADMIN_OIDC_REDIRECT_URI is not set".to_owned());
    };
    if let Err(problem) = check_endpoint_url("PLAESY_ADMIN_OIDC_ISSUER", issuer) {
        return OidcSetup::Invalid(problem);
    }
    if client_id.is_empty()
        || client_id.len() > 255
        || client_id
            .chars()
            .any(|c| c.is_whitespace() || !c.is_ascii())
    {
        return OidcSetup::Invalid(
            "PLAESY_ADMIN_OIDC_CLIENT_ID must be 1 to 255 ASCII characters without spaces"
                .to_owned(),
        );
    }
    if let Err(problem) = check_endpoint_url("PLAESY_ADMIN_OIDC_REDIRECT_URI", redirect_uri) {
        return OidcSetup::Invalid(problem);
    }
    let path = redirect_uri
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|at| &rest[at..]));
    if path.is_none_or(|path| path.len() <= 1) {
        return OidcSetup::Invalid(
            "PLAESY_ADMIN_OIDC_REDIRECT_URI must include a path, such as /callback".to_owned(),
        );
    }
    OidcSetup::Valid(OidcSettings {
        issuer: issuer.to_owned(),
        client_id: client_id.to_owned(),
        redirect_uri: redirect_uri.to_owned(),
    })
}

fn oidc_setup() -> OidcSetup {
    validate_oidc_settings(
        option_env!("PLAESY_ADMIN_OIDC_ISSUER"),
        option_env!("PLAESY_ADMIN_OIDC_CLIENT_ID"),
        option_env!("PLAESY_ADMIN_OIDC_REDIRECT_URI"),
    )
}

#[cfg(test)]
mod oidc_tests {
    use super::{validate_oidc_settings, OidcSetup};

    const ISSUER: &str = "https://auth.example.test/realms/plaesy";
    const CLIENT: &str = "plaesy-admin";
    const REDIRECT: &str = "https://admin.example.test/callback";

    fn valid(issuer: &str, client: &str, redirect: &str) -> OidcSetup {
        validate_oidc_settings(Some(issuer), Some(client), Some(redirect))
    }

    #[test]
    fn nothing_configured_is_missing_not_valid() {
        assert_eq!(validate_oidc_settings(None, None, None), OidcSetup::Missing);
    }

    #[test]
    fn complete_https_settings_are_valid() {
        assert!(
            matches!(valid(ISSUER, CLIENT, REDIRECT), OidcSetup::Valid(s) if s.client_id == CLIENT)
        );
    }

    #[test]
    fn loopback_http_is_allowed_for_local_identity_providers_only() {
        assert!(matches!(
            valid(
                "http://localhost:8080/realms/plaesy",
                CLIENT,
                "http://localhost:3000/callback"
            ),
            OidcSetup::Valid(_)
        ));
        assert!(matches!(
            valid("http://idp.example.test/realms/plaesy", CLIENT, REDIRECT),
            OidcSetup::Invalid(msg) if msg.contains("PLAESY_ADMIN_OIDC_ISSUER")
        ));
    }

    #[test]
    fn partial_configuration_names_the_missing_setting() {
        assert_eq!(
            validate_oidc_settings(Some(ISSUER), None, Some(REDIRECT)),
            OidcSetup::Invalid("PLAESY_ADMIN_OIDC_CLIENT_ID is not set".to_owned())
        );
        assert_eq!(
            validate_oidc_settings(None, Some(CLIENT), Some(REDIRECT)),
            OidcSetup::Invalid("PLAESY_ADMIN_OIDC_ISSUER is not set".to_owned())
        );
    }

    #[test]
    fn issuer_with_query_fragment_userinfo_or_no_host_is_rejected() {
        for issuer in [
            "https://auth.example.test/realms/plaesy?x=1",
            "https://auth.example.test/realms/plaesy#frag",
            "https://user:pw@auth.example.test/realms/plaesy",
            "https:///realms/plaesy",
            "auth.example.test/realms/plaesy",
            "ftp://auth.example.test/realms/plaesy",
        ] {
            assert!(
                matches!(valid(issuer, CLIENT, REDIRECT), OidcSetup::Invalid(_)),
                "accepted issuer {issuer}"
            );
        }
    }

    #[test]
    fn client_id_must_be_non_empty_ascii_without_spaces() {
        for client in ["", "has space", "ünïcode", &"a".repeat(256)] {
            assert!(
                matches!(valid(ISSUER, client, REDIRECT), OidcSetup::Invalid(msg) if msg.contains("CLIENT_ID")),
                "accepted client id {client:?}"
            );
        }
    }

    #[test]
    fn redirect_uri_needs_https_or_loopback_and_a_path() {
        assert!(matches!(
            valid(ISSUER, CLIENT, "https://admin.example.test"),
            OidcSetup::Invalid(msg) if msg.contains("REDIRECT_URI")
        ));
        assert!(matches!(
            valid(ISSUER, CLIENT, "https://admin.example.test/callback?next=/"),
            OidcSetup::Invalid(_)
        ));
        assert!(matches!(
            valid(ISSUER, CLIENT, "http://admin.example.test/callback"),
            OidcSetup::Invalid(_)
        ));
    }
}

#[component]
fn AdminApp() -> Element {
    let readiness = readiness();
    let auth_ready = readiness[0] != AdminReadiness::OidcSessionMissing;
    let oidc = oidc_setup();
    let api = api_config();
    let token = use_signal(|| None::<String>);
    let mut org_id = use_signal(String::new);
    let mut admin_id = use_signal(String::new);
    let mut member_org = use_signal(String::new);
    let mut member_user = use_signal(String::new);
    let mut member_role = use_signal(|| "member".to_owned());
    let mut workspace = use_signal(String::new);
    let mut role_workspace = use_signal(String::new);
    let mut workspace_org = use_signal(String::new);
    let mut project_id = use_signal(String::new);
    let mut project_workspace = use_signal(String::new);
    let mut role_name = use_signal(String::new);
    let mut role_default = use_signal(|| "view".to_owned());
    let mut assign_user = use_signal(String::new);
    let mut assign_role = use_signal(String::new);
    // UX-ADMIN-005: each form and list action has its own busy flag, result, and error.
    let mut create_org_status = use_signal(FormStatus::default);
    let mut add_member_status = use_signal(FormStatus::default);
    let mut create_workspace_status = use_signal(FormStatus::default);
    let mut create_project_status = use_signal(FormStatus::default);
    let mut define_role_status = use_signal(FormStatus::default);
    let mut assign_role_status = use_signal(FormStatus::default);
    // `None` means "not loaded". It is never filled with placeholder rows.
    let mut orgs = use_signal(|| None::<Vec<OrgSummary>>);
    let mut orgs_load = use_signal(FormStatus::default);
    // Member list of one organization: (organization id, members). `None` is "not loaded".
    let mut members = use_signal(|| None::<(String, Vec<OrgMember>)>);
    let mut members_load = use_signal(FormStatus::default);
    rsx! {
        style { {STYLE} {FORM_STYLE} }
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
                        h2 { match oidc.clone() {
                            OidcSetup::Missing => "Identity provider configuration required".to_owned(),
                            OidcSetup::Invalid(_) => "Identity provider configuration is invalid".to_owned(),
                            OidcSetup::Valid(_) => "Identity provider settings are valid".to_owned(),
                        } }
                        p { match oidc.clone() {
                            OidcSetup::Missing => "Set PLAESY_ADMIN_OIDC_ISSUER, PLAESY_ADMIN_OIDC_CLIENT_ID and PLAESY_ADMIN_OIDC_REDIRECT_URI at build time. Until then no sign-in is offered.".to_owned(),
                            OidcSetup::Invalid(problem) => problem,
                            OidcSetup::Valid(_) => "The settings are well formed, but this web client has no OIDC authorization callback, PKCE exchange, or session/logout endpoint yet. No login action is shown, and the page stays read-only until that integration exists.".to_owned(),
                        } }
                    }
                }
                if let Some(notice) = api_missing_notice(api.is_some()) {
                    p { class: "status-note", role: "alert", {notice} }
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
                        p { "The organization list and each organization's member list come from authenticated read routes. Workspace and project lists exist on the server but are not shown on this page yet." }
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
                    if let Some(reason) = action_block_reason(auth_ready, api.is_some()) {
                        p { class: "action-reason", {reason} }
                    }
                    button { disabled: !auth_ready || api.is_none() || orgs_load().busy, onclick: move |_| {
                        let Some(config) = api else { orgs_load.write().fail("Admin API URL is not configured."); return; };
                        orgs_load.write().start();
                        spawn(async move {
                            let path = tenancy_list_orgs_path();
                            match authorized_json_get(config.base_url, path, token().as_deref().unwrap_or_default()).await {
                                Ok(value) => match decode_org_list(&value) {
                                    Ok(list) => { orgs.set(Some(list)); orgs_load.write().done(); }
                                    Err(problem) => orgs_load.write().fail(problem.to_string()),
                                },
                                Err(problem) => orgs_load.write().fail(problem.to_string()),
                            }
                        });
                    }, if orgs_load().busy { "Loading…" } else { "Load organizations" } }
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
                                        button { disabled: !auth_ready || api.is_none() || members_load().busy, onclick: {
                                            let org_id = org.id.clone();
                                            move |_| {
                                                let Some(config) = api else { members_load.write().fail("Admin API URL is not configured."); return; };
                                                let org_id = org_id.clone();
                                                members_load.write().start();
                                                spawn(async move {
                                                    let path = tenancy_list_org_members_path(&org_id);
                                                    match authorized_json_get(config.base_url, &path, token().as_deref().unwrap_or_default()).await {
                                                        Ok(value) => match decode_member_list(&value) {
                                                            Ok(list) => { members.set(Some((org_id.clone(), list))); members_load.write().done(); }
                                                            Err(problem) => members_load.write().fail(problem.to_string()),
                                                        },
                                                        Err(problem) => members_load.write().fail(problem.to_string()),
                                                    }
                                                });
                                            }
                                        }, "Show members" }
                                    }
                                }
                            }
                        },
                    }
                }
                if let Some(message) = members_load().error {
                    p { role: "alert", "{message}" }
                }
                if let Some((org_name, list)) = members() {
                    section { class: "admin-actions", "aria-label": "Organization members", h2 { "Members of {org_name}" }
                        ul { "aria-label": "Members",
                            for member in list {
                                li { key: "{member.user}", "{member.user} · {member.role}" }
                            }
                        }
                    }
                }
                section { class: "admin-actions", h2 { "Tenant administration" }
                    p { "Creates and role changes use existing authorization-checked API routes. OIDC session establishment remains unavailable; actions stay disabled until host integration supplies authenticated session." }
                    if let Some(reason) = action_block_reason(auth_ready, api.is_some()) {
                        p { class: "action-reason", {reason} }
                    }
                    div { class: "admin-form",
                        h3 { "Create organization" }
                        label { "Organization ID", input { value: "{org_id}", oninput: move |event| org_id.set(event.value()) } }
                        label { "Initial admin user ID", input { value: "{admin_id}", oninput: move |event| admin_id.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || create_org_status().busy, onclick: move |_| {
                            let Some(config) = api else { create_org_status.write().fail("Admin API URL is not configured."); return; };
                            let request = tenancy_create_org_request(&org_id(), &admin_id());
                            create_org_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => create_org_status.write().succeed("Organization created."),
                                    Err(problem) => create_org_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if create_org_status().busy { "Saving…" } else { "Create organization" } }
                        if let Some(message) = create_org_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_org_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Add organization member" }
                        label { "Organization ID", input { value: "{member_org}", oninput: move |event| member_org.set(event.value()) } }
                        label { "User ID", input { value: "{member_user}", oninput: move |event| member_user.set(event.value()) } }
                        label { "Organization role", select { value: "{member_role}", oninput: move |event| member_role.set(event.value()), option { value: "member", "member" }, option { value: "admin", "admin" } } }
                        button { disabled: !auth_ready || api.is_none() || add_member_status().busy, onclick: move |_| {
                            let Some(config) = api else { add_member_status.write().fail("Admin API URL is not configured."); return; };
                            let request = tenancy_add_org_member_request(&member_org(), &member_user(), &member_role());
                            add_member_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => add_member_status.write().succeed("Organization member added."),
                                    Err(problem) => add_member_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if add_member_status().busy { "Saving…" } else { "Add member" } }
                        if let Some(message) = add_member_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = add_member_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create workspace" }
                        label { "Workspace ID", input { value: "{workspace}", oninput: move |event| workspace.set(event.value()) } }
                        label { "Organization ID", input { value: "{workspace_org}", oninput: move |event| workspace_org.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || create_workspace_status().busy, onclick: move |_| {
                            let Some(config) = api else { create_workspace_status.write().fail("Admin API URL is not configured."); return; };
                            let request = tenancy_create_workspace_request(&workspace(), &workspace_org());
                            create_workspace_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => create_workspace_status.write().succeed("Workspace created."),
                                    Err(problem) => create_workspace_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if create_workspace_status().busy { "Saving…" } else { "Create workspace" } }
                        if let Some(message) = create_workspace_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_workspace_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Create project" }
                        label { "Project ID", input { value: "{project_id}", oninput: move |event| project_id.set(event.value()) } }
                        label { "Workspace ID", input { value: "{project_workspace}", oninput: move |event| project_workspace.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || create_project_status().busy, onclick: move |_| {
                            let Some(config) = api else { create_project_status.write().fail("Admin API URL is not configured."); return; };
                            let request = tenancy_create_project_request(&project_id(), &project_workspace());
                            create_project_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => create_project_status.write().succeed("Project created."),
                                    Err(problem) => create_project_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if create_project_status().busy { "Saving…" } else { "Create project" } }
                        if let Some(message) = create_project_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = create_project_status().error { p { role: "alert", "{message}" } }
                    }
                    div { class: "admin-form",
                        h3 { "Define and assign workspace role" }
                        label { "Workspace ID", input { value: "{role_workspace}", oninput: move |event| role_workspace.set(event.value()) } }
                        label { "Role name", input { value: "{role_name}", oninput: move |event| role_name.set(event.value()) } }
                        label { "Default access", select { value: "{role_default}", oninput: move |event| role_default.set(event.value()), option { value: "none", "none" }, option { value: "view", "view" }, option { value: "edit", "edit" }, option { value: "full", "full" } } }
                        button { disabled: !auth_ready || api.is_none() || define_role_status().busy, onclick: move |_| {
                            let Some(config) = api else { define_role_status.write().fail("Admin API URL is not configured."); return; };
                            let definition = json!({"default": role_default(), "overrides": {}});
                            let request = tenancy_define_role_request(&role_workspace(), &role_name(), definition);
                            define_role_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => define_role_status.write().succeed("Workspace role defined."),
                                    Err(problem) => define_role_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if define_role_status().busy { "Saving…" } else { "Define role" } }
                        if let Some(message) = define_role_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = define_role_status().error { p { role: "alert", "{message}" } }
                        label { "User ID to assign", input { value: "{assign_user}", oninput: move |event| assign_user.set(event.value()) } }
                        label { "Role name to assign", input { value: "{assign_role}", oninput: move |event| assign_role.set(event.value()) } }
                        button { disabled: !auth_ready || api.is_none() || assign_role_status().busy, onclick: move |_| {
                            let Some(config) = api else { assign_role_status.write().fail("Admin API URL is not configured."); return; };
                            let request = tenancy_assign_workspace_role_request(&role_workspace(), &assign_user(), &assign_role());
                            assign_role_status.write().start();
                            spawn(async move {
                                match authorized_json_mutation(config.base_url, &request, token().as_deref().unwrap_or_default()).await {
                                    Ok(_) => assign_role_status.write().succeed("Workspace role assigned."),
                                    Err(problem) => assign_role_status.write().fail(problem.to_string()),
                                }
                            });
                        }, if assign_role_status().busy { "Saving…" } else { "Assign role" } }
                        if let Some(message) = assign_role_status().result { p { role: "status", "{message}" } }
                        if let Some(message) = assign_role_status().error { p { role: "alert", "{message}" } }
                    }
                }
                p { class: "foot", "No passwords, fake identities, or tenant data are synthesized. Membership and role changes require the real server authorization checks." }
            }
        }
    }
}
