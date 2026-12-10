//! Bentuk data datar dari [`Tenancy`] untuk penyimpanan. Adapter membaca dan menulis bentuk ini;
//! semua aturan tetap di modul induk.

use super::*;

/// Seluruh state tenancy dalam bentuk datar.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    /// Pengguna yang terdaftar.
    pub users: Vec<UserId>,
    /// Super admin.
    pub super_admins: Vec<UserId>,
    /// Tenant (organisasi).
    pub orgs: Vec<OrgRecord>,
    /// Workspace.
    pub workspaces: Vec<WorkspaceRecord>,
    /// Proyek.
    pub projects: Vec<ProjectRecord>,
    /// Agen dan grant-nya.
    pub agents: Vec<AgentRecord>,
    /// Transfer proyek yang menunggu penerimaan.
    pub pending_transfers: Vec<(ProjectId, UserId)>,
    /// Catatan audit, urut dari yang tertua.
    pub audit: Vec<AuditEntry>,
}

/// Satu tenant.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrgRecord {
    /// Identitas tenant.
    pub id: OrgId,
    /// Anggota dan peran mereka di tenant.
    pub members: Vec<(UserId, OrgRole)>,
    /// Status fitur untuk tenant ini.
    pub features: Vec<(FeatureId, FeatureStatus)>,
}

/// Satu workspace.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceRecord {
    /// Identitas workspace.
    pub id: WorkspaceId,
    /// Tenant pemilik workspace.
    pub org: OrgId,
    /// Pemilik workspace.
    pub owner: UserId,
    /// Peran yang didefinisikan di workspace.
    pub roles: Vec<(RoleId, RoleDef)>,
    /// Anggota workspace dan perannya.
    pub members: Vec<(UserId, RoleId)>,
}

/// Satu proyek.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectRecord {
    /// Identitas proyek.
    pub id: ProjectId,
    /// Workspace induk.
    pub workspace: WorkspaceId,
    /// Pemilik proyek.
    pub owner: UserId,
    /// Anggota proyek dan peran langsung mereka.
    pub members: Vec<(UserId, RoleId)>,
}

/// Satu agen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AgentRecord {
    /// Identitas agen.
    pub id: AgentId,
    /// Proyek tempat agen terikat.
    pub project: ProjectId,
    /// Grant per fitur.
    pub grants: Vec<(FeatureId, Level)>,
    /// True jika grant sudah dicabut.
    pub revoked: bool,
}

impl Tenancy {
    /// Mengambil seluruh state dalam bentuk datar.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            users: self.users.iter().cloned().collect(),
            super_admins: self.super_admins.iter().cloned().collect(),
            orgs: self
                .orgs
                .iter()
                .map(|(id, record)| OrgRecord {
                    id: id.clone(),
                    members: record
                        .members
                        .iter()
                        .map(|(u, r)| (u.clone(), *r))
                        .collect(),
                    features: record
                        .features
                        .iter()
                        .map(|(f, s)| (f.clone(), *s))
                        .collect(),
                })
                .collect(),
            workspaces: self
                .workspaces
                .iter()
                .map(|(id, ws)| WorkspaceRecord {
                    id: id.clone(),
                    org: ws.org.clone(),
                    owner: ws.owner.clone(),
                    roles: ws
                        .roles
                        .iter()
                        .map(|(r, d)| (r.clone(), d.clone()))
                        .collect(),
                    members: ws
                        .members
                        .iter()
                        .map(|(u, r)| (u.clone(), r.clone()))
                        .collect(),
                })
                .collect(),
            projects: self
                .projects
                .iter()
                .map(|(id, p)| ProjectRecord {
                    id: id.clone(),
                    workspace: p.workspace.clone(),
                    owner: p.owner.clone(),
                    members: p
                        .members
                        .iter()
                        .map(|(u, r)| (u.clone(), r.clone()))
                        .collect(),
                })
                .collect(),
            agents: self
                .agents
                .iter()
                .map(|(id, a)| AgentRecord {
                    id: id.clone(),
                    project: a.project.clone(),
                    grants: a.grants.iter().map(|(f, l)| (f.clone(), *l)).collect(),
                    revoked: a.revoked,
                })
                .collect(),
            pending_transfers: self
                .pending_transfers
                .iter()
                .map(|(p, u)| (p.clone(), u.clone()))
                .collect(),
            audit: self.audit.clone(),
        }
    }

    /// Membangun ulang tenancy dari bentuk datar. Tidak memeriksa aturan; data diasumsikan
    /// sudah berasal dari [`Tenancy::snapshot`].
    #[must_use]
    pub fn from_snapshot(snapshot: Snapshot) -> Self {
        Self {
            users: snapshot.users.into_iter().collect(),
            super_admins: snapshot.super_admins.into_iter().collect(),
            orgs: snapshot
                .orgs
                .into_iter()
                .map(|o| {
                    (
                        o.id,
                        Organization {
                            members: o.members.into_iter().collect(),
                            features: o.features.into_iter().collect(),
                        },
                    )
                })
                .collect(),
            workspaces: snapshot
                .workspaces
                .into_iter()
                .map(|w| {
                    (
                        w.id,
                        Workspace {
                            org: w.org,
                            owner: w.owner,
                            roles: w.roles.into_iter().collect(),
                            members: w.members.into_iter().collect(),
                        },
                    )
                })
                .collect(),
            projects: snapshot
                .projects
                .into_iter()
                .map(|p| {
                    (
                        p.id,
                        Project {
                            workspace: p.workspace,
                            owner: p.owner,
                            members: p.members.into_iter().collect(),
                        },
                    )
                })
                .collect(),
            agents: snapshot
                .agents
                .into_iter()
                .map(|a| {
                    (
                        a.id,
                        Agent {
                            project: a.project,
                            grants: a.grants.into_iter().collect(),
                            revoked: a.revoked,
                        },
                    )
                })
                .collect(),
            pending_transfers: snapshot.pending_transfers.into_iter().collect(),
            audit: snapshot.audit,
        }
    }
}

impl Level {
    /// Kode teks untuk penyimpanan.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::View => "view",
            Self::Edit => "edit",
            Self::Full => "full",
        }
    }

    /// Membaca kode teks. `None` jika tidak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "none" => Self::None,
            "view" => Self::View,
            "edit" => Self::Edit,
            "full" => Self::Full,
            _ => return None,
        })
    }
}

impl FeatureStatus {
    /// Kode teks untuk penyimpanan.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Maintenance => "maintenance",
            Self::Disabled => "disabled",
        }
    }

    /// Membaca kode teks. `None` jika tidak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "active" => Self::Active,
            "maintenance" => Self::Maintenance,
            "disabled" => Self::Disabled,
            _ => return None,
        })
    }
}

impl OrgRole {
    /// Kode teks untuk penyimpanan.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }

    /// Membaca kode teks. `None` jika tidak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "admin" => Self::Admin,
            "member" => Self::Member,
            _ => return None,
        })
    }
}

impl Denial {
    /// Kode teks untuk audit.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::UnknownPrincipal => "unknown_principal",
            Self::UnknownScope => "unknown_scope",
            Self::UnknownRole => "unknown_role",
            Self::NotMember => "not_member",
            Self::InsufficientLevel => "insufficient_level",
            Self::FeatureDisabled => "feature_disabled",
            Self::FeatureInMaintenance => "feature_in_maintenance",
            Self::NotSuperAdmin => "not_super_admin",
            Self::NotOwner => "not_owner",
            Self::WrongProject => "wrong_project",
            Self::NoGrant => "no_grant",
            Self::Revoked => "revoked",
            Self::NoPendingTransfer => "no_pending_transfer",
            Self::AlreadyExists => "already_exists",
        }
    }

    /// Membaca kode teks. `None` jika tidak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "unknown_principal" => Self::UnknownPrincipal,
            "unknown_scope" => Self::UnknownScope,
            "unknown_role" => Self::UnknownRole,
            "not_member" => Self::NotMember,
            "insufficient_level" => Self::InsufficientLevel,
            "feature_disabled" => Self::FeatureDisabled,
            "feature_in_maintenance" => Self::FeatureInMaintenance,
            "not_super_admin" => Self::NotSuperAdmin,
            "not_owner" => Self::NotOwner,
            "wrong_project" => Self::WrongProject,
            "no_grant" => Self::NoGrant,
            "revoked" => Self::Revoked,
            "no_pending_transfer" => Self::NoPendingTransfer,
            "already_exists" => Self::AlreadyExists,
            _ => return None,
        })
    }
}
