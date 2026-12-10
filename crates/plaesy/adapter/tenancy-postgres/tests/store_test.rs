//! Test integrasi penyimpanan tenancy. Butuh instance PostgreSQL yang bisa diakses lewat
//! `PLAESY_TEST_POSTGRES_URL`, misalnya `postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration`.
//! Tanpa variabel itu test dilewati dengan pesan.

use std::collections::BTreeMap;

use plaesy_adapter_tenancy_postgres::{MigrationState, TenancyStore, SCHEMA_VERSION};
use plaesy_domain_identity::identity::ProjectId;
use plaesy_domain_identity::tenancy::{
    AgentId, Denial, FeatureId, FeatureStatus, Level, OrgId, OrgRole, Tenancy, UserId, WorkspaceId,
};
use postgres::{Client, NoTls};

const TABLES: &[&str] = &[
    "audit_log",
    "pending_transfers",
    "agent_grants",
    "agents",
    "project_members",
    "projects",
    "workspace_members",
    "workspace_role_overrides",
    "workspace_roles",
    "workspaces",
    "org_features",
    "org_members",
    "orgs",
    "super_admins",
    "users",
    "schema_migrations",
];

fn user(id: &str) -> UserId {
    UserId::new(id)
}

fn feature(id: &str) -> FeatureId {
    FeatureId::new(id)
}

/// Membangun tenancy: root super admin, tenant `org-a` dengan W1 dan P1, agen di P1.
fn build() -> Tenancy {
    let mut t = Tenancy::new();
    for name in ["root", "alice", "carol"] {
        t.register_user(user(name));
    }
    t.bootstrap_super_admin(&user("root")).unwrap();
    t.create_org(&user("root"), OrgId::new("org-a"), &user("alice"))
        .unwrap();
    t.set_org_feature_status(
        &user("root"),
        &OrgId::new("org-a"),
        feature("tasks"),
        FeatureStatus::Active,
    )
    .unwrap();
    t.set_org_feature_status(
        &user("root"),
        &OrgId::new("org-a"),
        feature("reports"),
        FeatureStatus::Maintenance,
    )
    .unwrap();
    t.create_workspace(WorkspaceId::new("w1"), &OrgId::new("org-a"), &user("alice"))
        .unwrap();
    t.create_project(
        ProjectId::new("p1"),
        &WorkspaceId::new("w1"),
        &user("alice"),
    )
    .unwrap();
    t.add_org_member(
        &user("root"),
        &OrgId::new("org-a"),
        user("carol"),
        OrgRole::Member,
    )
    .unwrap();
    t.assign_workspace_role(
        &user("alice"),
        &WorkspaceId::new("w1"),
        user("carol"),
        plaesy_domain_identity::tenancy::RoleId::new("member"),
    )
    .unwrap();
    t.add_agent(
        AgentId::new("a1"),
        ProjectId::new("p1"),
        BTreeMap::from([(feature("tasks"), Level::Edit)]),
    )
    .unwrap();
    // Keputusan yang masuk audit: satu izin, satu tolakan (maintenance untuk tulis).
    t.authorize_user(
        &user("carol"),
        &ProjectId::new("p1"),
        &feature("tasks"),
        Level::Edit,
    )
    .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &ProjectId::new("p1"),
            &feature("reports"),
            Level::Edit
        ),
        Err(Denial::FeatureInMaintenance)
    );
    t
}

/// Builds two persisted tenants with a member who is authorized in only tenant A.
fn build_two_tenants() -> Tenancy {
    let mut t = Tenancy::new();
    for name in ["root", "alice", "bob", "carol"] {
        t.register_user(user(name));
    }
    t.bootstrap_super_admin(&user("root")).unwrap();
    for (org_id, admin, workspace_id, project_id) in [
        ("org-a", "alice", "w-a", "p-a"),
        ("org-b", "bob", "w-b", "p-b"),
    ] {
        t.create_org(&user("root"), OrgId::new(org_id), &user(admin))
            .unwrap();
        t.set_org_feature_status(
            &user("root"),
            &OrgId::new(org_id),
            feature("tasks"),
            FeatureStatus::Active,
        )
        .unwrap();
        t.create_workspace(
            WorkspaceId::new(workspace_id),
            &OrgId::new(org_id),
            &user(admin),
        )
        .unwrap();
        t.create_project(
            ProjectId::new(project_id),
            &WorkspaceId::new(workspace_id),
            &user(admin),
        )
        .unwrap();
    }
    t.add_org_member(
        &user("root"),
        &OrgId::new("org-a"),
        user("carol"),
        OrgRole::Member,
    )
    .unwrap();
    t.assign_workspace_role(
        &user("alice"),
        &WorkspaceId::new("w-a"),
        user("carol"),
        plaesy_domain_identity::tenancy::RoleId::new("viewer"),
    )
    .unwrap();
    t.authorize_user(
        &user("carol"),
        &ProjectId::new("p-a"),
        &feature("tasks"),
        Level::View,
    )
    .unwrap();
    assert_eq!(
        t.authorize_user(
            &user("carol"),
            &ProjectId::new("p-b"),
            &feature("tasks"),
            Level::View,
        ),
        Err(Denial::NotMember)
    );
    t
}

/// Mengosongkan semua tabel tenancy dan membuat ulang skema dari nol.
fn reset(url: &str) {
    let mut client = Client::connect(url, NoTls).unwrap();
    for table in TABLES {
        client
            .batch_execute(&format!("DROP TABLE IF EXISTS {table} CASCADE;"))
            .unwrap();
    }
}

fn reset_migrations(url: &str, version: Option<i64>) {
    reset(url);
    if let Some(version) = version {
        let mut client = Client::connect(url, NoTls).unwrap();
        client
            .batch_execute(
                "CREATE TABLE schema_migrations (\
                    version BIGINT PRIMARY KEY,\
                    applied_at TIMESTAMPTZ NOT NULL,\
                    checksum TEXT NOT NULL\
                )",
            )
            .unwrap();
        client
            .execute(
                "INSERT INTO schema_migrations (version, applied_at, checksum) \
                 VALUES ($1, NOW(), 'legacy-test')",
                &[&version],
            )
            .unwrap();
    }
}

#[test]
fn postgres_round_trip_and_append_only_audit() {
    let Ok(url) = std::env::var("PLAESY_TEST_POSTGRES_URL") else {
        eprintln!("dilewati: set PLAESY_TEST_POSTGRES_URL untuk menjalankan test PostgreSQL");
        return;
    };
    reset(&url);
    let mut store = TenancyStore::connect(&url).unwrap();
    store.migrate().unwrap();
    store.migrate().unwrap(); // Skema harus aman diulang.

    let original = build();
    store.save(&original).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded.snapshot(), original.snapshot());

    // Menyimpan ulang tanpa perubahan tidak menggandakan audit.
    store.save(&loaded).unwrap();
    let again = store.load().unwrap();
    assert_eq!(again.snapshot(), original.snapshot());
    assert_eq!(again.audit().len(), original.audit().len());

    // Keputusan baru bertambah di audit, dan baris lama tetap sama.
    let mut changed = again;
    let _ = changed.authorize_agent(
        &AgentId::new("a1"),
        &ProjectId::new("p1"),
        &feature("tasks"),
        Level::Full,
    );
    store.save(&changed).unwrap();
    let reloaded = store.load().unwrap();
    assert_eq!(reloaded.audit().len(), original.audit().len() + 1);
    assert_eq!(
        &reloaded.audit()[..original.audit().len()],
        original.audit()
    );
    let last = reloaded.audit().last().unwrap();
    assert!(!last.allowed);
    assert_eq!(last.reason, Some(Denial::NoGrant));
}

#[test]
fn postgres_preserves_cross_tenant_isolation_and_append_only_audit() {
    let Ok(url) = std::env::var("PLAESY_TEST_POSTGRES_URL") else {
        eprintln!("dilewati: set PLAESY_TEST_POSTGRES_URL untuk menjalankan test PostgreSQL");
        return;
    };

    reset(&url);
    let mut store = TenancyStore::connect(&url).unwrap();
    let original = build_two_tenants();
    store.save(&original).unwrap();

    let mut loaded = store.load().unwrap();
    assert_eq!(
        loaded.orgs_visible_to(&user("carol")),
        vec![plaesy_domain_identity::tenancy::OrgView {
            id: OrgId::new("org-a"),
            your_role: Some(OrgRole::Member),
            features: vec![(feature("tasks"), FeatureStatus::Active)],
        }]
    );
    assert_eq!(
        loaded.org_workspaces_visible_to(&user("carol"), &OrgId::new("org-b")),
        Err(Denial::UnknownScope)
    );
    assert_eq!(
        loaded.workspace_projects_visible_to(&user("carol"), &WorkspaceId::new("w-b")),
        Err(Denial::UnknownScope)
    );
    assert_eq!(
        loaded.authorize_user(
            &user("carol"),
            &ProjectId::new("p-b"),
            &feature("tasks"),
            Level::View,
        ),
        Err(Denial::NotMember)
    );

    let before = loaded.audit().to_vec();
    let last_before = before.last().cloned().unwrap();
    assert!(!last_before.allowed);
    assert_eq!(last_before.reason, Some(Denial::NotMember));

    assert_eq!(
        loaded.authorize_user(
            &user("carol"),
            &ProjectId::new("p-b"),
            &feature("tasks"),
            Level::Edit,
        ),
        Err(Denial::NotMember)
    );
    store.save(&loaded).unwrap();

    let reloaded = store.load().unwrap();
    assert_eq!(reloaded.audit().len(), before.len() + 1);
    assert_eq!(&reloaded.audit()[..before.len()], before.as_slice());
    assert_eq!(
        reloaded.audit().last().unwrap().reason,
        Some(Denial::NotMember)
    );
    assert_eq!(reloaded.audit().last().unwrap().project, "p-b");
}

#[test]
fn postgres_migration_lifecycle_is_versioned_and_fails_closed() {
    let Ok(url) = std::env::var("PLAESY_TEST_POSTGRES_URL") else {
        eprintln!("dilewati: set PLAESY_TEST_POSTGRES_URL untuk menjalankan test PostgreSQL");
        return;
    };

    reset_migrations(&url, None);
    let mut store = TenancyStore::connect(&url).unwrap();
    assert_eq!(store.schema_version().unwrap(), Some(SCHEMA_VERSION));
    assert_eq!(
        store.migration_status().unwrap().state,
        MigrationState::Current
    );

    reset_migrations(&url, Some(0));
    let mut upgraded = TenancyStore::connect(&url).unwrap();
    assert_eq!(upgraded.schema_version().unwrap(), Some(SCHEMA_VERSION));

    reset_migrations(&url, Some(SCHEMA_VERSION + 1));
    let error = match TenancyStore::connect(&url) {
        Ok(_) => panic!("unsupported schema was accepted"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("unsupported schema version"));

    reset_migrations(&url, Some(0));
    let mut client = Client::connect(&url, NoTls).unwrap();
    client
        .batch_execute("CREATE TABLE users (id TEXT PRIMARY KEY)")
        .unwrap();
    drop(client);
    let error = match TenancyStore::connect(&url) {
        Ok(_) => panic!("partially applied schema was accepted"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("partially applied"));

    reset_migrations(&url, Some(SCHEMA_VERSION));
    let error = match TenancyStore::connect(&url) {
        Ok(_) => panic!("checksum-mismatched schema was accepted"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("partially applied"));
}
