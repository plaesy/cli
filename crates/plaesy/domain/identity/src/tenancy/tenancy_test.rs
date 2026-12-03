//! Matriks uji ADR 0012: setiap aturan default-deny punya test yang gagal bila dilanggar.

use super::*;

fn user(id: &str) -> UserId {
    UserId::new(id)
}

fn project(id: &str) -> ProjectId {
    ProjectId::new(id)
}

fn feature(id: &str) -> FeatureId {
    FeatureId::new(id)
}

fn role(id: &str) -> RoleId {
    RoleId::new(id)
}

fn org(id: &str) -> OrgId {
    OrgId::new(id)
}

fn ws(id: &str) -> WorkspaceId {
    WorkspaceId::new(id)
}

/// Super admin `root`. Tenant A (`org-a`, admin alice) with W1 and P1 (alice owner).
/// Tenant B (`org-b`, admin bob) with W2 and P2 (bob owner). Features tasks, reports and
/// billing are enabled for both tenants. Carol, dave, and erin are registered users with no roles.
fn setup() -> Tenancy {
    let mut t = Tenancy::new();
    for name in ["root", "alice", "bob", "carol", "dave", "erin"] {
        t.register_user(user(name));
    }
    t.bootstrap_super_admin(&user("root")).unwrap();
    t.create_org(&user("root"), org("org-a"), &user("alice"))
        .unwrap();
    t.create_org(&user("root"), org("org-b"), &user("bob"))
        .unwrap();
    for tenant in ["org-a", "org-b"] {
        for f in ["tasks", "reports", "billing"] {
            t.set_org_feature(&user("root"), &org(tenant), feature(f), true)
                .unwrap();
        }
    }
    t.create_workspace(ws("w1"), &org("org-a"), &user("alice"))
        .unwrap();
    t.create_workspace(ws("w2"), &org("org-b"), &user("bob"))
        .unwrap();
    t.create_project(project("p1"), &ws("w1"), &user("alice"))
        .unwrap();
    t.create_project(project("p2"), &ws("w2"), &user("bob"))
        .unwrap();
    t
}

/// Makes `who` a member of tenant A and gives them the built-in role `role_name` in W1.
fn join_w1(t: &mut Tenancy, who: &str, role_name: &str) {
    t.add_org_member(&user("root"), &org("org-a"), user(who), OrgRole::Member)
        .unwrap();
    t.assign_workspace_role(&user("alice"), &ws("w1"), user(who), role(role_name))
        .unwrap();
}

#[test]
fn only_super_admin_creates_tenants() {
    let mut t = setup();
    assert_eq!(
        t.create_org(&user("alice"), org("org-c"), &user("carol")),
        Err(Denial::NotSuperAdmin)
    );
}

#[test]
fn bootstrap_super_admin_runs_once() {
    let mut t = setup();
    assert_eq!(
        t.bootstrap_super_admin(&user("alice")),
        Err(Denial::AlreadyExists)
    );
}

#[test]
fn tenant_admin_cannot_manage_another_tenant() {
    let mut t = setup();
    assert_eq!(
        t.define_role(
            &user("alice"),
            &ws("w2"),
            role("x"),
            RoleDef::uniform(Level::Full)
        ),
        Err(Denial::NotOwner)
    );
    assert_eq!(
        t.add_org_member(
            &user("alice"),
            &org("org-b"),
            user("carol"),
            OrgRole::Member
        ),
        Err(Denial::NotOwner)
    );
}

#[test]
fn only_super_admin_toggles_tenant_features() {
    let mut t = setup();
    assert_eq!(
        t.set_org_feature(&user("alice"), &org("org-a"), feature("reports"), false),
        Err(Denial::NotSuperAdmin)
    );
}

#[test]
fn super_admin_reaches_every_tenant() {
    let mut t = setup();
    assert_eq!(
        t.authorize_user(
            &user("root"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("root"),
            &project("p2"),
            &feature("tasks"),
            Level::Full
        ),
        Ok(())
    );
}

#[test]
fn disabled_feature_is_refused_for_everyone_including_super_admin() {
    let mut t = setup();
    t.set_org_feature(&user("root"), &org("org-a"), feature("reports"), false)
        .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Err(Denial::FeatureDisabled)
    );
    assert_eq!(
        t.authorize_user(
            &user("root"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Err(Denial::FeatureDisabled)
    );
    // Other features of the same tenant are unaffected.
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Ok(())
    );
}

#[test]
fn multi_tenant_user_reaches_projects_in_both_tenants() {
    let mut t = setup();
    t.add_org_member(&user("root"), &org("org-b"), user("carol"), OrgRole::Member)
        .unwrap();
    join_w1(&mut t, "carol", "member");
    t.assign_workspace_role(&user("bob"), &ws("w2"), user("carol"), role("viewer"))
        .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p2"),
            &feature("tasks"),
            Level::View
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p2"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::InsufficientLevel)
    );
}

#[test]
fn workspace_role_needs_tenant_membership_first() {
    let mut t = setup();
    assert_eq!(
        t.assign_workspace_role(&user("alice"), &ws("w1"), user("dave"), role("member")),
        Err(Denial::NotMember)
    );
}

#[test]
fn member_of_another_tenant_cannot_reach_project() {
    let mut t = setup();
    join_w1(&mut t, "carol", "member");
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p2"),
            &feature("tasks"),
            Level::View
        ),
        Err(Denial::NotMember)
    );
}

#[test]
fn admin_defined_role_sets_level_per_feature() {
    let mut t = setup();
    // "analyst": full on tasks, view on reports, nothing on billing.
    t.define_role(
        &user("alice"),
        &ws("w1"),
        role("analyst"),
        RoleDef {
            default: Level::None,
            overrides: BTreeMap::from([
                (feature("tasks"), Level::Full),
                (feature("reports"), Level::View),
            ]),
        },
    )
    .unwrap();
    join_w1(&mut t, "carol", "analyst");

    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("reports"),
            Level::Edit
        ),
        Err(Denial::InsufficientLevel)
    );
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("billing"),
            Level::View
        ),
        Err(Denial::InsufficientLevel)
    );
}

#[test]
fn non_admin_cannot_define_or_assign_roles() {
    let mut t = setup();
    join_w1(&mut t, "carol", "member");
    assert_eq!(
        t.define_role(
            &user("carol"),
            &ws("w1"),
            role("everything"),
            RoleDef::uniform(Level::Full)
        ),
        Err(Denial::NotOwner)
    );
    join_w1(&mut t, "dave", "viewer");
    assert_eq!(
        t.assign_workspace_role(&user("carol"), &ws("w1"), user("dave"), role("member")),
        Err(Denial::NotOwner)
    );
}

#[test]
fn viewer_role_cannot_edit_any_feature() {
    let mut t = setup();
    join_w1(&mut t, "dave", "viewer");
    assert_eq!(
        t.authorize_user(
            &user("dave"),
            &project("p1"),
            &feature("tasks"),
            Level::View
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("dave"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::InsufficientLevel)
    );
}

#[test]
fn project_role_cannot_exceed_workspace_role() {
    let mut t = setup();
    // Alice owns P1 but drops to viewer on P1. Her workspace role is still owner (Full),
    // so the project role alone must cap her.
    t.set_project_role(
        &user("alice"),
        &project("p1"),
        user("alice"),
        role("viewer"),
    )
    .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("tasks"),
            Level::View
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::InsufficientLevel)
    );
}

#[test]
fn project_transfer_without_acceptance_keeps_previous_owner() {
    let mut t = setup();
    join_w1(&mut t, "erin", "member");
    t.propose_project_transfer(&user("alice"), &project("p1"), user("erin"))
        .unwrap();
    // Not accepted: alice keeps full access, erin does not gain it.
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("erin"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Err(Denial::InsufficientLevel)
    );
    // Accepted: erin is owner, but her workspace role is member (edit), so the cap holds.
    // Alice drops to member (edit).
    t.accept_project_transfer(&user("erin"), &project("p1"))
        .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("erin"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Err(Denial::InsufficientLevel)
    );
    assert_eq!(
        t.authorize_user(
            &user("erin"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("p1"),
            &feature("tasks"),
            Level::Full
        ),
        Err(Denial::InsufficientLevel)
    );
}

#[test]
fn workspace_transfer_by_non_owner_is_denied() {
    let mut t = setup();
    join_w1(&mut t, "carol", "member");
    assert_eq!(
        t.transfer_workspace(&user("carol"), &ws("w1"), user("alice")),
        Err(Denial::NotOwner)
    );
}

#[test]
fn unknown_project_and_unknown_user_fail_closed() {
    let mut t = setup();
    assert_eq!(
        t.authorize_user(
            &user("alice"),
            &project("missing"),
            &feature("tasks"),
            Level::View
        ),
        Err(Denial::UnknownScope)
    );
    assert_eq!(
        t.authorize_user(
            &user("mallory"),
            &project("p1"),
            &feature("tasks"),
            Level::View
        ),
        Err(Denial::UnknownPrincipal)
    );
}

#[test]
fn agent_grant_in_one_project_does_not_reach_another() {
    let mut t = setup();
    t.add_agent(
        AgentId::new("a1"),
        project("p1"),
        BTreeMap::from([(feature("tasks"), Level::Edit)]),
    )
    .unwrap();
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p2"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::WrongProject)
    );
}

#[test]
fn revoked_agent_is_denied_on_next_request() {
    let mut t = setup();
    t.add_agent(
        AgentId::new("a1"),
        project("p1"),
        BTreeMap::from([(feature("tasks"), Level::Edit)]),
    )
    .unwrap();
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Ok(())
    );
    t.revoke_agent(&AgentId::new("a1"));
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p1"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::Revoked)
    );
}

#[test]
fn agent_outside_its_project_is_denied_and_audited() {
    let mut t = setup();
    t.add_agent(
        AgentId::new("a1"),
        project("p1"),
        BTreeMap::from([(feature("tasks"), Level::Edit)]),
    )
    .unwrap();
    let before = t.audit().len();
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p2"),
            &feature("tasks"),
            Level::Edit
        ),
        Err(Denial::WrongProject)
    );
    let entries = t.audit();
    assert_eq!(entries.len(), before + 1);
    let last = entries.last().unwrap();
    assert!(!last.allowed);
    assert_eq!(last.reason, Some(Denial::WrongProject));
    assert_eq!(last.project, "p2");
}

#[test]
fn agent_is_denied_when_feature_is_disabled_for_tenant() {
    let mut t = setup();
    t.add_agent(
        AgentId::new("a1"),
        project("p1"),
        BTreeMap::from([(feature("reports"), Level::View)]),
    )
    .unwrap();
    t.set_org_feature(&user("root"), &org("org-a"), feature("reports"), false)
        .unwrap();
    assert_eq!(
        t.authorize_agent(
            &AgentId::new("a1"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Err(Denial::FeatureDisabled)
    );
}

#[test]
fn maintenance_status_allows_reads_and_refuses_writes_for_everyone() {
    let mut t = setup();
    t.set_org_feature_status(
        &user("root"),
        &org("org-a"),
        feature("reports"),
        FeatureStatus::Maintenance,
    )
    .unwrap();
    // Reads still work for a tenant member and for the super admin.
    join_w1(&mut t, "carol", "member");
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Ok(())
    );
    assert_eq!(
        t.authorize_user(
            &user("root"),
            &project("p1"),
            &feature("reports"),
            Level::View
        ),
        Ok(())
    );
    // Writes are refused, even for the super admin.
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("reports"),
            Level::Edit
        ),
        Err(Denial::FeatureInMaintenance)
    );
    assert_eq!(
        t.authorize_user(
            &user("root"),
            &project("p1"),
            &feature("reports"),
            Level::Full
        ),
        Err(Denial::FeatureInMaintenance)
    );
    // Setting the status back to active restores writes.
    t.set_org_feature_status(
        &user("root"),
        &org("org-a"),
        feature("reports"),
        FeatureStatus::Active,
    )
    .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &project("p1"),
            &feature("reports"),
            Level::Edit
        ),
        Ok(())
    );
}

#[test]
fn only_super_admin_sets_feature_status() {
    let mut t = setup();
    assert_eq!(
        t.set_org_feature_status(
            &user("alice"),
            &org("org-a"),
            feature("reports"),
            FeatureStatus::Maintenance
        ),
        Err(Denial::NotSuperAdmin)
    );
}

#[test]
fn org_listing_shows_super_admin_all_tenants_without_membership_role() {
    let t = setup();
    let views = t.orgs_visible_to(&user("root"));
    let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["org-a", "org-b"]);
    assert!(views.iter().all(|v| v.your_role.is_none()));
    assert!(views.iter().all(|v| v.features.len() == 3));
}

#[test]
fn org_listing_shows_member_only_their_own_tenant_with_role() {
    let mut t = setup();
    let alice = t.orgs_visible_to(&user("alice"));
    assert_eq!(alice.len(), 1);
    assert_eq!(alice[0].id, org("org-a"));
    assert_eq!(alice[0].your_role, Some(OrgRole::Admin));
    t.add_org_member(
        &user("alice"),
        &org("org-a"),
        user("carol"),
        OrgRole::Member,
    )
    .unwrap();
    let carol = t.orgs_visible_to(&user("carol"));
    assert_eq!(carol.len(), 1);
    assert_eq!(carol[0].id, org("org-a"));
    assert_eq!(carol[0].your_role, Some(OrgRole::Member));
}

#[test]
fn org_listing_is_empty_for_user_without_membership() {
    let t = setup();
    assert!(t.orgs_visible_to(&user("erin")).is_empty());
    assert!(t.orgs_visible_to(&user("unknown")).is_empty());
}

#[test]
fn org_listing_omits_disabled_features() {
    let mut t = setup();
    t.set_org_feature_status(
        &user("root"),
        &org("org-a"),
        feature("billing"),
        FeatureStatus::Disabled,
    )
    .unwrap();
    t.set_org_feature_status(
        &user("root"),
        &org("org-a"),
        feature("reports"),
        FeatureStatus::Maintenance,
    )
    .unwrap();
    let views = t.orgs_visible_to(&user("alice"));
    let features = &views[0].features;
    assert!(features.iter().all(|(f, _)| f != &feature("billing")));
    assert!(features.contains(&(feature("reports"), FeatureStatus::Maintenance)));
}

/// Setup plus carol as an ordinary member of tenant A (not a workspace member).
fn setup_with_carol_member() -> Tenancy {
    let mut t = setup();
    t.add_org_member(
        &user("alice"),
        &org("org-a"),
        user("carol"),
        OrgRole::Member,
    )
    .unwrap();
    t
}

/// Owner decision (2026-12-01, revocable): every member of an organization sees the full member
/// list, and so does a super admin.
#[test]
fn every_org_member_and_super_admin_sees_the_full_member_list() {
    let t = setup_with_carol_member();
    let full = vec![
        (user("alice"), OrgRole::Admin),
        (user("carol"), OrgRole::Member),
    ];
    assert_eq!(
        t.org_members_visible_to(&user("root"), &org("org-a")),
        Ok(full.clone())
    );
    assert_eq!(
        t.org_members_visible_to(&user("alice"), &org("org-a")),
        Ok(full.clone())
    );
    assert_eq!(
        t.org_members_visible_to(&user("carol"), &org("org-a")),
        Ok(full)
    );
}

#[test]
fn outsiders_get_the_same_answer_as_a_missing_tenant() {
    let t = setup_with_carol_member();
    // Tenant admin of another tenant, a registered user with no membership, and a missing tenant.
    let unknown = Denial::UnknownScope;
    assert_eq!(
        t.org_members_visible_to(&user("bob"), &org("org-a")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.org_members_visible_to(&user("dave"), &org("org-a")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.org_members_visible_to(&user("alice"), &org("org-x")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.org_workspaces_visible_to(&user("bob"), &org("org-a")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.org_workspaces_visible_to(&user("alice"), &org("org-x")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.workspace_projects_visible_to(&user("bob"), &ws("w1")),
        Err(unknown.clone())
    );
    assert_eq!(
        t.workspace_projects_visible_to(&user("alice"), &ws("w9")),
        Err(unknown)
    );
}

#[test]
fn workspaces_follow_tenant_membership() {
    let t = setup_with_carol_member();
    assert_eq!(
        t.org_workspaces_visible_to(&user("carol"), &org("org-a")),
        Ok(vec![ws("w1")])
    );
    assert_eq!(
        t.org_workspaces_visible_to(&user("root"), &org("org-a")),
        Ok(vec![ws("w1")])
    );
    // Tenant B's workspace never appears under tenant A.
    assert_eq!(
        t.org_workspaces_visible_to(&user("bob"), &org("org-b")),
        Ok(vec![ws("w2")])
    );
}

#[test]
fn projects_follow_the_stored_workspace_tenant() {
    let t = setup_with_carol_member();
    assert_eq!(
        t.workspace_projects_visible_to(&user("carol"), &ws("w1")),
        Ok(vec![project("p1")])
    );
    assert_eq!(
        t.workspace_projects_visible_to(&user("root"), &ws("w2")),
        Ok(vec![project("p2")])
    );
}
