//! Penyimpanan PostgreSQL untuk model tenancy (ADR 0012).
//!
//! Setiap tabel yang berisi data tenant membawa `organization_id`; tabel proyek juga membawa
//! `project_id`. Audit tidak memuat tenant karena tidak semua keputusan punya proyek yang dikenal.
//! [`TenancyStore::save`] menulis seluruh state dalam satu transaksi. Audit hanya bertambah: baris
//! yang sudah ada tidak diubah.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use plaesy_domain_identity::identity::ProjectId;
use plaesy_domain_identity::tenancy::{
    AgentId, AgentRecord, AuditEntry, Denial, FeatureId, FeatureStatus, Level, OrgId, OrgRecord,
    OrgRole, ProjectRecord, RoleDef, RoleId, Snapshot, Tenancy, UserId, WorkspaceId,
    WorkspaceRecord,
};
use plaesy_service::port::tenancy::TenancyRepository;
use postgres::{Client, NoTls, Transaction};

/// The latest schema version understood by this adapter.
pub const SCHEMA_VERSION: i64 = 1;
const MIGRATION_CHECKSUM: &str = "tenancy-postgres-schema-v1";
const MIGRATION_TABLE: &str = "schema_migrations";
const EXPECTED_TABLES: &[&str] = &[
    "users",
    "super_admins",
    "orgs",
    "org_members",
    "org_features",
    "workspaces",
    "workspace_roles",
    "workspace_role_overrides",
    "workspace_members",
    "projects",
    "project_members",
    "agents",
    "agent_grants",
    "pending_transfers",
    "audit_log",
];

/// Observable migration state. It contains no connection details or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationState {
    Fresh,
    UpgradeRequired,
    Current,
    Unsupported,
    PartiallyApplied,
}

/// A non-secret snapshot of database migration compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationStatus {
    pub version: Option<i64>,
    pub supported_version: i64,
    pub state: MigrationState,
}

/// Skema tabel. Aman dijalankan berulang.
pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY
);
CREATE TABLE IF NOT EXISTS super_admins (
    user_id TEXT PRIMARY KEY REFERENCES users(id)
);
CREATE TABLE IF NOT EXISTS orgs (
    id TEXT PRIMARY KEY
);
CREATE TABLE IF NOT EXISTS org_members (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    user_id TEXT NOT NULL REFERENCES users(id),
    role TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    PRIMARY KEY (organization_id, user_id)
);
CREATE TABLE IF NOT EXISTS org_features (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    feature TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'maintenance', 'disabled')),
    PRIMARY KEY (organization_id, feature)
);
CREATE TABLE IF NOT EXISTS workspaces (
    id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    owner_id TEXT NOT NULL REFERENCES users(id)
);
CREATE TABLE IF NOT EXISTS workspace_roles (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    role_id TEXT NOT NULL,
    default_level TEXT NOT NULL CHECK (default_level IN ('none', 'view', 'edit', 'full')),
    PRIMARY KEY (workspace_id, role_id)
);
CREATE TABLE IF NOT EXISTS workspace_role_overrides (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    workspace_id TEXT NOT NULL,
    role_id TEXT NOT NULL,
    feature TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('none', 'view', 'edit', 'full')),
    PRIMARY KEY (workspace_id, role_id, feature),
    FOREIGN KEY (workspace_id, role_id) REFERENCES workspace_roles(workspace_id, role_id)
);
CREATE TABLE IF NOT EXISTS workspace_members (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    user_id TEXT NOT NULL REFERENCES users(id),
    role_id TEXT NOT NULL,
    PRIMARY KEY (workspace_id, user_id),
    FOREIGN KEY (workspace_id, role_id) REFERENCES workspace_roles(workspace_id, role_id)
);
CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    workspace_id TEXT NOT NULL REFERENCES workspaces(id),
    owner_id TEXT NOT NULL REFERENCES users(id)
);
CREATE TABLE IF NOT EXISTS project_members (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    project_id TEXT NOT NULL REFERENCES projects(id),
    user_id TEXT NOT NULL REFERENCES users(id),
    role_id TEXT NOT NULL,
    PRIMARY KEY (project_id, user_id)
);
CREATE TABLE IF NOT EXISTS agents (
    id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    project_id TEXT NOT NULL REFERENCES projects(id),
    revoked BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE TABLE IF NOT EXISTS agent_grants (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    agent_id TEXT NOT NULL REFERENCES agents(id),
    feature TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('none', 'view', 'edit', 'full')),
    PRIMARY KEY (agent_id, feature)
);
CREATE TABLE IF NOT EXISTS pending_transfers (
    organization_id TEXT NOT NULL REFERENCES orgs(id),
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    user_id TEXT NOT NULL REFERENCES users(id)
);
CREATE TABLE IF NOT EXISTS audit_log (
    seq BIGINT PRIMARY KEY,
    principal TEXT NOT NULL,
    project TEXT NOT NULL,
    feature TEXT NOT NULL,
    needed TEXT NOT NULL CHECK (needed IN ('none', 'view', 'edit', 'full')),
    allowed BOOLEAN NOT NULL,
    reason TEXT
);
"#;

/// Menghapus state yang bisa berubah. Urutan dari anak ke induk agar kunci asing terpenuhi.
/// `audit_log` sengaja tidak disentuh.
const CLEAR: &str = "
DELETE FROM pending_transfers;
DELETE FROM agent_grants;
DELETE FROM agents;
DELETE FROM project_members;
DELETE FROM projects;
DELETE FROM workspace_members;
DELETE FROM workspace_role_overrides;
DELETE FROM workspace_roles;
DELETE FROM workspaces;
DELETE FROM org_features;
DELETE FROM org_members;
DELETE FROM orgs;
DELETE FROM super_admins;
DELETE FROM users;
";

/// Kesalahan penyimpanan.
#[derive(Debug)]
pub enum StoreError {
    /// Kesalahan dari driver atau server PostgreSQL.
    Db(postgres::Error),
    /// Data di database tidak sesuai bentuk yang dikenal.
    Corrupt(String),
    /// Database schema is unsupported or only partially applied.
    Migration(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Db(error) => write!(f, "postgres: {error}"),
            Self::Corrupt(detail) => write!(f, "data tenancy tidak valid: {detail}"),
            Self::Migration(detail) => write!(f, "schema migration failed: {detail}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<postgres::Error> for StoreError {
    fn from(error: postgres::Error) -> Self {
        Self::Db(error)
    }
}

/// Penyimpanan tenancy di PostgreSQL.
pub struct TenancyStore {
    client: Client,
}

impl TenancyStore {
    /// Membuka koneksi. `url` berbentuk `postgres://user@host:port/database`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Db`] bila koneksi gagal.
    pub fn connect(url: &str) -> Result<Self, StoreError> {
        let mut store = Self {
            client: Client::connect(url, NoTls)?,
        };
        store.migrate()?;
        Ok(store)
    }

    /// Applies all supported migrations atomically and refuses incompatible schemas.
    pub fn migrate(&mut self) -> Result<(), StoreError> {
        self.client.batch_execute(&format!(
            "CREATE TABLE IF NOT EXISTS {MIGRATION_TABLE} (\
                version BIGINT PRIMARY KEY,\
                applied_at TIMESTAMPTZ NOT NULL,\
                checksum TEXT NOT NULL\
            )"
        ))?;

        let status = self.migration_status()?;
        match status.state {
            MigrationState::Unsupported => {
                return Err(StoreError::Migration(format!(
                    "unsupported schema version {:?}; supported version is {SCHEMA_VERSION}",
                    status.version
                )))
            }
            MigrationState::PartiallyApplied => {
                return Err(StoreError::Migration("partially applied schema".to_owned()))
            }
            MigrationState::Current => return Ok(()),
            MigrationState::Fresh | MigrationState::UpgradeRequired => {}
        }

        let from = status.version.unwrap_or(0);
        if from > SCHEMA_VERSION {
            return Err(StoreError::Migration(format!(
                "unsupported schema version {from}; supported version is {SCHEMA_VERSION}"
            )));
        }
        if from == 0 {
            let mut tx = self.client.transaction()?;
            tx.batch_execute(SCHEMA)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at, checksum) VALUES ($1, NOW(), $2)",
                &[&SCHEMA_VERSION, &MIGRATION_CHECKSUM],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Returns migration compatibility without exposing connection details or credentials.
    pub fn migration_status(&mut self) -> Result<MigrationStatus, StoreError> {
        migration_status(&mut self.client)
    }

    /// Returns the highest applied schema version, if migration metadata exists.
    pub fn schema_version(&mut self) -> Result<Option<i64>, StoreError> {
        Ok(self.migration_status()?.version)
    }

    /// Membaca seluruh state tenancy.
    ///
    /// # Errors
    ///
    /// [`StoreError::Db`] atau [`StoreError::Corrupt`].
    pub fn load(&mut self) -> Result<Tenancy, StoreError> {
        Ok(Tenancy::from_snapshot(read_snapshot(&mut self.client)?))
    }

    /// Menulis seluruh state tenancy dalam satu transaksi. Audit hanya menambah baris baru.
    ///
    /// # Errors
    ///
    /// [`StoreError::Db`] bila transaksi gagal, atau [`StoreError::Corrupt`] bila relasi tenant
    /// tidak lengkap.
    pub fn save(&mut self, tenancy: &Tenancy) -> Result<(), StoreError> {
        let snapshot = tenancy.snapshot();
        let mut tx = self.client.transaction()?;
        tx.batch_execute(CLEAR)?;
        write_snapshot(&mut tx, &snapshot)?;
        tx.commit()?;
        Ok(())
    }
}

impl TenancyRepository for TenancyStore {
    type Error = StoreError;

    fn load(&mut self) -> Result<Tenancy, Self::Error> {
        Self::load(self)
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), Self::Error> {
        Self::save(self, tenancy)
    }
}

fn migration_status(client: &mut Client) -> Result<MigrationStatus, StoreError> {
    let metadata_exists = client
        .query_one(
            "SELECT to_regclass($1::text) IS NOT NULL",
            &[&MIGRATION_TABLE],
        )?
        .get::<_, bool>(0);
    if !metadata_exists {
        let present = expected_table_count(client)?;
        let state = if present == 0 {
            MigrationState::Fresh
        } else if present == EXPECTED_TABLES.len() {
            MigrationState::UpgradeRequired
        } else {
            MigrationState::PartiallyApplied
        };
        return Ok(MigrationStatus {
            version: None,
            supported_version: SCHEMA_VERSION,
            state,
        });
    }

    let rows = client.query(
        "SELECT version, checksum FROM schema_migrations ORDER BY version",
        &[],
    )?;
    let version = rows.last().map(|row| row.get::<_, i64>(0));
    if rows.iter().any(|row| {
        let version = row.get::<_, i64>(0);
        !(0..=SCHEMA_VERSION).contains(&version)
    }) {
        return Ok(MigrationStatus {
            version,
            supported_version: SCHEMA_VERSION,
            state: MigrationState::Unsupported,
        });
    }
    if rows.iter().any(|row| {
        row.get::<_, i64>(0) == SCHEMA_VERSION && row.get::<_, String>(1) != MIGRATION_CHECKSUM
    }) {
        return Ok(MigrationStatus {
            version,
            supported_version: SCHEMA_VERSION,
            state: MigrationState::PartiallyApplied,
        });
    }

    let present = expected_table_count(client)?;
    let state = match version {
        None if present == 0 => MigrationState::Fresh,
        None if present == EXPECTED_TABLES.len() => MigrationState::UpgradeRequired,
        None => MigrationState::PartiallyApplied,
        Some(0) if present == 0 => MigrationState::UpgradeRequired,
        Some(0) => MigrationState::PartiallyApplied,
        Some(current) if current == SCHEMA_VERSION && present == EXPECTED_TABLES.len() => {
            MigrationState::Current
        }
        Some(_) => MigrationState::PartiallyApplied,
    };
    Ok(MigrationStatus {
        version,
        supported_version: SCHEMA_VERSION,
        state,
    })
}

fn expected_table_count(client: &mut Client) -> Result<usize, StoreError> {
    let mut count = 0;
    for table in EXPECTED_TABLES {
        let exists = client
            .query_one("SELECT to_regclass($1::text) IS NOT NULL", &[table])?
            .get::<_, bool>(0);
        if exists {
            count += 1;
        }
    }
    Ok(count)
}

fn group<K: Ord, V>(rows: Vec<(K, V)>) -> BTreeMap<K, Vec<V>> {
    let mut map: BTreeMap<K, Vec<V>> = BTreeMap::new();
    for (key, value) in rows {
        map.entry(key).or_default().push(value);
    }
    map
}

fn corrupt(what: &str, text: &str) -> StoreError {
    StoreError::Corrupt(format!("{what} tidak dikenal: {text}"))
}

fn parse_level(text: &str) -> Result<Level, StoreError> {
    Level::parse(text).ok_or_else(|| corrupt("level", text))
}

fn parse_status(text: &str) -> Result<FeatureStatus, StoreError> {
    FeatureStatus::parse(text).ok_or_else(|| corrupt("status fitur", text))
}

fn parse_org_role(text: &str) -> Result<OrgRole, StoreError> {
    OrgRole::parse(text).ok_or_else(|| corrupt("peran organisasi", text))
}

fn parse_denial(text: &str) -> Result<Denial, StoreError> {
    Denial::parse(text).ok_or_else(|| corrupt("alasan audit", text))
}

fn read_snapshot(client: &mut Client) -> Result<Snapshot, StoreError> {
    let users = client
        .query("SELECT id FROM users ORDER BY id", &[])?
        .iter()
        .map(|r| UserId::new(r.get::<_, String>(0)))
        .collect();
    let super_admins = client
        .query("SELECT user_id FROM super_admins ORDER BY user_id", &[])?
        .iter()
        .map(|r| UserId::new(r.get::<_, String>(0)))
        .collect();

    let mut org_members = group(
        client
            .query(
                "SELECT organization_id, user_id, role FROM org_members ORDER BY 1, 2",
                &[],
            )?
            .iter()
            .map(|r| {
                Ok((
                    r.get::<_, String>(0),
                    (
                        UserId::new(r.get::<_, String>(1)),
                        parse_org_role(&r.get::<_, String>(2))?,
                    ),
                ))
            })
            .collect::<Result<Vec<_>, StoreError>>()?,
    );
    let mut org_features = group(
        client
            .query(
                "SELECT organization_id, feature, status FROM org_features ORDER BY 1, 2",
                &[],
            )?
            .iter()
            .map(|r| {
                Ok((
                    r.get::<_, String>(0),
                    (
                        FeatureId::new(r.get::<_, String>(1)),
                        parse_status(&r.get::<_, String>(2))?,
                    ),
                ))
            })
            .collect::<Result<Vec<_>, StoreError>>()?,
    );
    let orgs = client
        .query("SELECT id FROM orgs ORDER BY id", &[])?
        .iter()
        .map(|r| {
            let id = r.get::<_, String>(0);
            OrgRecord {
                members: org_members.remove(&id).unwrap_or_default(),
                features: org_features.remove(&id).unwrap_or_default(),
                id: OrgId::new(id),
            }
        })
        .collect();

    // Peran workspace: dasar dari `workspace_roles`, lalu override per fitur.
    let mut role_defaults: BTreeMap<(String, String), RoleDef> = BTreeMap::new();
    for r in client.query(
        "SELECT workspace_id, role_id, default_level FROM workspace_roles ORDER BY 1, 2",
        &[],
    )? {
        let key = (r.get::<_, String>(0), r.get::<_, String>(1));
        let default = parse_level(&r.get::<_, String>(2))?;
        role_defaults.insert(
            key,
            RoleDef {
                default,
                overrides: BTreeMap::new(),
            },
        );
    }
    for r in client.query(
        "SELECT workspace_id, role_id, feature, level FROM workspace_role_overrides",
        &[],
    )? {
        let key = (r.get::<_, String>(0), r.get::<_, String>(1));
        let level = parse_level(&r.get::<_, String>(3))?;
        let def = role_defaults.get_mut(&key).ok_or_else(|| {
            StoreError::Corrupt(format!("override tanpa peran: {}/{}", key.0, key.1))
        })?;
        def.overrides
            .insert(FeatureId::new(r.get::<_, String>(2)), level);
    }
    let mut roles_by_ws = group(
        role_defaults
            .into_iter()
            .map(|((ws, role), def)| (ws, (RoleId::new(role), def)))
            .collect(),
    );
    let mut ws_members = group(
        client
            .query(
                "SELECT workspace_id, user_id, role_id FROM workspace_members ORDER BY 1, 2",
                &[],
            )?
            .iter()
            .map(|r| {
                (
                    r.get::<_, String>(0),
                    (
                        UserId::new(r.get::<_, String>(1)),
                        RoleId::new(r.get::<_, String>(2)),
                    ),
                )
            })
            .collect(),
    );
    let workspaces = client
        .query(
            "SELECT id, organization_id, owner_id FROM workspaces ORDER BY id",
            &[],
        )?
        .iter()
        .map(|r| {
            let id = r.get::<_, String>(0);
            WorkspaceRecord {
                roles: roles_by_ws.remove(&id).unwrap_or_default(),
                members: ws_members.remove(&id).unwrap_or_default(),
                id: WorkspaceId::new(id),
                org: OrgId::new(r.get::<_, String>(1)),
                owner: UserId::new(r.get::<_, String>(2)),
            }
        })
        .collect();

    let mut project_members = group(
        client
            .query(
                "SELECT project_id, user_id, role_id FROM project_members ORDER BY 1, 2",
                &[],
            )?
            .iter()
            .map(|r| {
                (
                    r.get::<_, String>(0),
                    (
                        UserId::new(r.get::<_, String>(1)),
                        RoleId::new(r.get::<_, String>(2)),
                    ),
                )
            })
            .collect(),
    );
    let projects = client
        .query(
            "SELECT id, workspace_id, owner_id FROM projects ORDER BY id",
            &[],
        )?
        .iter()
        .map(|r| {
            let id = r.get::<_, String>(0);
            ProjectRecord {
                members: project_members.remove(&id).unwrap_or_default(),
                id: ProjectId::new(id),
                workspace: WorkspaceId::new(r.get::<_, String>(1)),
                owner: UserId::new(r.get::<_, String>(2)),
            }
        })
        .collect();

    let mut agent_grants = group(
        client
            .query(
                "SELECT agent_id, feature, level FROM agent_grants ORDER BY 1, 2",
                &[],
            )?
            .iter()
            .map(|r| {
                Ok((
                    r.get::<_, String>(0),
                    (
                        FeatureId::new(r.get::<_, String>(1)),
                        parse_level(&r.get::<_, String>(2))?,
                    ),
                ))
            })
            .collect::<Result<Vec<_>, StoreError>>()?,
    );
    let agents = client
        .query(
            "SELECT id, project_id, revoked FROM agents ORDER BY id",
            &[],
        )?
        .iter()
        .map(|r| {
            let id = r.get::<_, String>(0);
            AgentRecord {
                grants: agent_grants.remove(&id).unwrap_or_default(),
                id: AgentId::new(id),
                project: ProjectId::new(r.get::<_, String>(1)),
                revoked: r.get::<_, bool>(2),
            }
        })
        .collect();

    let pending_transfers = client
        .query(
            "SELECT project_id, user_id FROM pending_transfers ORDER BY 1",
            &[],
        )?
        .iter()
        .map(|r| {
            (
                ProjectId::new(r.get::<_, String>(0)),
                UserId::new(r.get::<_, String>(1)),
            )
        })
        .collect();

    let mut audit = Vec::new();
    for r in client.query(
        "SELECT principal, project, feature, needed, allowed, reason FROM audit_log ORDER BY seq",
        &[],
    )? {
        let reason = match r.get::<_, Option<String>>(5) {
            Some(text) => Some(parse_denial(&text)?),
            None => None,
        };
        audit.push(AuditEntry {
            principal: r.get::<_, String>(0),
            project: r.get::<_, String>(1),
            feature: r.get::<_, String>(2),
            needed: parse_level(&r.get::<_, String>(3))?,
            allowed: r.get::<_, bool>(4),
            reason,
        });
    }

    Ok(Snapshot {
        users,
        super_admins,
        orgs,
        workspaces,
        projects,
        agents,
        pending_transfers,
        audit,
    })
}

fn write_snapshot(tx: &mut Transaction<'_>, snap: &Snapshot) -> Result<(), StoreError> {
    let ws_org: HashMap<&str, &str> = snap
        .workspaces
        .iter()
        .map(|w| (w.id.as_str(), w.org.as_str()))
        .collect();
    let project_org: HashMap<&str, &str> = snap
        .projects
        .iter()
        .map(|p| {
            ws_org
                .get(p.workspace.as_str())
                .map(|org| (p.id.as_str(), *org))
                .ok_or_else(|| {
                    StoreError::Corrupt(format!("proyek {} tanpa workspace", p.id.as_str()))
                })
        })
        .collect::<Result<_, _>>()?;
    let org_of_project = |project: &str| -> Result<&str, StoreError> {
        project_org
            .get(project)
            .copied()
            .ok_or_else(|| StoreError::Corrupt(format!("proyek {project} tanpa tenant")))
    };

    for user in &snap.users {
        tx.execute("INSERT INTO users (id) VALUES ($1)", &[&user.as_str()])?;
    }
    for user in &snap.super_admins {
        tx.execute(
            "INSERT INTO super_admins (user_id) VALUES ($1)",
            &[&user.as_str()],
        )?;
    }
    for org in &snap.orgs {
        tx.execute("INSERT INTO orgs (id) VALUES ($1)", &[&org.id.as_str()])?;
    }
    for org in &snap.orgs {
        for (user, role) in &org.members {
            tx.execute(
                "INSERT INTO org_members (organization_id, user_id, role) VALUES ($1, $2, $3)",
                &[&org.id.as_str(), &user.as_str(), &role.as_str()],
            )?;
        }
        for (feature, status) in &org.features {
            tx.execute(
                "INSERT INTO org_features (organization_id, feature, status) VALUES ($1, $2, $3)",
                &[&org.id.as_str(), &feature.as_str(), &status.as_str()],
            )?;
        }
    }
    for ws in &snap.workspaces {
        tx.execute(
            "INSERT INTO workspaces (id, organization_id, owner_id) VALUES ($1, $2, $3)",
            &[&ws.id.as_str(), &ws.org.as_str(), &ws.owner.as_str()],
        )?;
    }
    for ws in &snap.workspaces {
        for (role_id, def) in &ws.roles {
            tx.execute(
                "INSERT INTO workspace_roles (organization_id, workspace_id, role_id, default_level) \
                 VALUES ($1, $2, $3, $4)",
                &[
                    &ws.org.as_str(),
                    &ws.id.as_str(),
                    &role_id.as_str(),
                    &def.default.as_str(),
                ],
            )?;
            for (feature, level) in &def.overrides {
                tx.execute(
                    "INSERT INTO workspace_role_overrides \
                     (organization_id, workspace_id, role_id, feature, level) \
                     VALUES ($1, $2, $3, $4, $5)",
                    &[
                        &ws.org.as_str(),
                        &ws.id.as_str(),
                        &role_id.as_str(),
                        &feature.as_str(),
                        &level.as_str(),
                    ],
                )?;
            }
        }
        for (user, role_id) in &ws.members {
            tx.execute(
                "INSERT INTO workspace_members (organization_id, workspace_id, user_id, role_id) \
                 VALUES ($1, $2, $3, $4)",
                &[
                    &ws.org.as_str(),
                    &ws.id.as_str(),
                    &user.as_str(),
                    &role_id.as_str(),
                ],
            )?;
        }
    }
    for project in &snap.projects {
        let org = org_of_project(project.id.as_str())?;
        tx.execute(
            "INSERT INTO projects (id, organization_id, workspace_id, owner_id) \
             VALUES ($1, $2, $3, $4)",
            &[
                &project.id.as_str(),
                &org,
                &project.workspace.as_str(),
                &project.owner.as_str(),
            ],
        )?;
        for (user, role_id) in &project.members {
            tx.execute(
                "INSERT INTO project_members (organization_id, project_id, user_id, role_id) \
                 VALUES ($1, $2, $3, $4)",
                &[
                    &org,
                    &project.id.as_str(),
                    &user.as_str(),
                    &role_id.as_str(),
                ],
            )?;
        }
    }
    for agent in &snap.agents {
        let org = org_of_project(agent.project.as_str())?;
        tx.execute(
            "INSERT INTO agents (id, organization_id, project_id, revoked) VALUES ($1, $2, $3, $4)",
            &[
                &agent.id.as_str(),
                &org,
                &agent.project.as_str(),
                &agent.revoked,
            ],
        )?;
        for (feature, level) in &agent.grants {
            tx.execute(
                "INSERT INTO agent_grants (organization_id, agent_id, feature, level) \
                 VALUES ($1, $2, $3, $4)",
                &[&org, &agent.id.as_str(), &feature.as_str(), &level.as_str()],
            )?;
        }
    }
    for (project, user) in &snap.pending_transfers {
        let org = org_of_project(project.as_str())?;
        tx.execute(
            "INSERT INTO pending_transfers (organization_id, project_id, user_id) \
             VALUES ($1, $2, $3)",
            &[&org, &project.as_str(), &user.as_str()],
        )?;
    }
    for (seq, entry) in snap.audit.iter().enumerate() {
        let seq = i64::try_from(seq)
            .map_err(|_| StoreError::Corrupt("audit terlalu panjang".to_owned()))?;
        let reason = entry.reason.as_ref().map(Denial::as_str);
        tx.execute(
            "INSERT INTO audit_log (seq, principal, project, feature, needed, allowed, reason) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (seq) DO NOTHING",
            &[
                &seq,
                &entry.principal,
                &entry.project,
                &entry.feature,
                &entry.needed.as_str(),
                &entry.allowed,
                &reason,
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod boundary_tests {
    use super::TenancyStore;
    use plaesy_service::port::tenancy::TenancyRepository;

    fn assert_repository<T: TenancyRepository>() {}

    #[test]
    fn postgres_store_implements_the_service_tenancy_port() {
        assert_repository::<TenancyStore>();
    }
}
