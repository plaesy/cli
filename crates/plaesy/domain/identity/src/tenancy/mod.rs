//! Model hierarki ADR 0012: organisasi (tenant) > workspace > proyek.
//!
//! - Super admin mengakses semua tenant dan mengelola tenant. Hanya super admin yang membuat
//!   organisasi, menetapkan admin tenant, dan mengatur fitur tiap tenant.
//! - Admin tenant hanya mengelola tenant-nya sendiri. Seorang pengguna boleh menjadi anggota
//!   lebih dari satu tenant (multi-tenant), ditetapkan oleh super admin atau admin tenant itu.
//! - Setiap tenant mengatur fitur mana yang aktif. Fitur yang nonaktif ditolak untuk semua,
//!   termasuk super admin.
//! - Peran (`RoleDef`) memberi level akses per fitur: `None` < `View` < `Edit` < `Full`.
//!   Level efektif per fitur = minimum(peran proyek, peran workspace).
//! - Default-deny: fitur tanpa level berarti `None`; prinsipal atau proyek yang tidak dikenal
//!   ditolak (fail closed). Agen hanya punya grant per proyek.
//! - Setiap keputusan dicatat di [`Tenancy::audit`], baik yang mengizinkan maupun yang menolak.

use std::collections::{BTreeMap, BTreeSet};

use crate::identity::ProjectId;

mod snapshot;
pub use snapshot::{AgentRecord, OrgRecord, ProjectRecord, Snapshot, WorkspaceRecord};

macro_rules! id_type {
    ($name:ident) => {
        /// Stable identifier.
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Wraps an identifier.
            #[must_use]
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// Returns the identifier text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

id_type!(OrgId);
id_type!(WorkspaceId);
id_type!(UserId);
id_type!(AgentId);
id_type!(FeatureId);
id_type!(RoleId);

/// Access level for one feature. The order is the privilege order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Level {
    /// No access.
    None,
    /// Read only.
    View,
    /// Read and change.
    Edit,
    /// Everything the feature offers, including management of that feature.
    Full,
}

/// A role: a default level for every feature, with per-feature overrides.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RoleDef {
    /// Level for every feature without an override.
    pub default: Level,
    /// Per-feature levels that replace `default`.
    pub overrides: BTreeMap<FeatureId, Level>,
}

impl RoleDef {
    /// Level this role gives for `feature`.
    #[must_use]
    pub fn level(&self, feature: &FeatureId) -> Level {
        self.overrides.get(feature).copied().unwrap_or(self.default)
    }

    /// A role with the same level for every feature.
    #[must_use]
    pub fn uniform(level: Level) -> Self {
        Self {
            default: level,
            overrides: BTreeMap::new(),
        }
    }
}

/// Status of a feature for one tenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FeatureStatus {
    /// Fully available.
    Active,
    /// Read only. Writes are refused for everyone, super admins included. Use for planned work.
    Maintenance,
    /// Refused for everyone, super admins included.
    Disabled,
}

/// Role inside an organization (tenant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OrgRole {
    /// Manages this tenant: its workspaces, roles, members, and project transfers.
    Admin,
    /// Belongs to the tenant only.
    Member,
}

/// One tenant as a single user may see it. See [`Tenancy::orgs_visible_to`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgView {
    /// Tenant identity.
    pub id: OrgId,
    /// The viewer's role in this tenant, or `None` if the viewer is only a super admin here.
    pub your_role: Option<OrgRole>,
    /// Stored feature statuses (`Active` or `Maintenance`; disabled features are not stored).
    pub features: Vec<(FeatureId, FeatureStatus)>,
}

/// Why a request was denied or a setup step was refused.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Denial {
    /// The user or agent is not registered.
    UnknownPrincipal,
    /// The organization, workspace, or project does not exist.
    UnknownScope,
    /// The workspace has no role with that id.
    UnknownRole,
    /// The user has no membership that reaches the project.
    NotMember,
    /// The effective level for the feature is below what was needed.
    InsufficientLevel,
    /// The feature is turned off for the project's tenant.
    FeatureDisabled,
    /// The feature is in maintenance for the tenant: reads only, no writes.
    FeatureInMaintenance,
    /// The actor is not a super admin.
    NotSuperAdmin,
    /// The actor is not allowed to change this object.
    NotOwner,
    /// The agent is bound to another project.
    WrongProject,
    /// The agent has no grant at the needed level for this feature.
    NoGrant,
    /// The agent's grants were revoked.
    Revoked,
    /// No transfer is pending for this project, or the actor is not the proposed owner.
    NoPendingTransfer,
    /// The object already exists, or the bootstrap super admin is already set.
    AlreadyExists,
}

/// One recorded decision.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AuditEntry {
    /// Who attempted the action.
    pub principal: String,
    /// Project the action targeted.
    pub project: String,
    /// Feature the action targeted.
    pub feature: String,
    /// Level the action needed.
    pub needed: Level,
    /// True when the action was allowed.
    pub allowed: bool,
    /// Denial reason when not allowed.
    pub reason: Option<Denial>,
}

const ROLE_OWNER: &str = "owner";
const ROLE_MEMBER: &str = "member";
const ROLE_VIEWER: &str = "viewer";

#[derive(Debug, Clone)]
struct Organization {
    members: BTreeMap<UserId, OrgRole>,
    features: BTreeMap<FeatureId, FeatureStatus>,
}

#[derive(Debug, Clone)]
struct Workspace {
    org: OrgId,
    owner: UserId,
    roles: BTreeMap<RoleId, RoleDef>,
    members: BTreeMap<UserId, RoleId>,
}

#[derive(Debug, Clone)]
struct Project {
    workspace: WorkspaceId,
    owner: UserId,
    members: BTreeMap<UserId, RoleId>,
}

#[derive(Debug, Clone)]
struct Agent {
    project: ProjectId,
    grants: BTreeMap<FeatureId, Level>,
    revoked: bool,
}

/// The tenant hierarchy, its roles, its feature switches, and its authorization state.
#[derive(Debug, Default)]
pub struct Tenancy {
    users: BTreeSet<UserId>,
    super_admins: BTreeSet<UserId>,
    orgs: BTreeMap<OrgId, Organization>,
    workspaces: BTreeMap<WorkspaceId, Workspace>,
    projects: BTreeMap<ProjectId, Project>,
    agents: BTreeMap<AgentId, Agent>,
    pending_transfers: BTreeMap<ProjectId, UserId>,
    audit: Vec<AuditEntry>,
}

impl Tenancy {
    /// Creates an empty hierarchy with no super admin yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a user who may hold roles or be a super admin.
    pub fn register_user(&mut self, user: UserId) {
        self.users.insert(user);
    }

    /// Sets the first super admin. Succeeds only while no super admin exists (bootstrap).
    ///
    /// # Errors
    ///
    /// `UnknownPrincipal` if `user` is not registered; `AlreadyExists` if a super admin is set.
    pub fn bootstrap_super_admin(&mut self, user: &UserId) -> Result<(), Denial> {
        self.require_user(user)?;
        if !self.super_admins.is_empty() {
            return Err(Denial::AlreadyExists);
        }
        self.super_admins.insert(user.clone());
        Ok(())
    }

    /// Makes `user` a super admin. Only a super admin may do this.
    ///
    /// # Errors
    ///
    /// `NotSuperAdmin` or `UnknownPrincipal`.
    pub fn add_super_admin(&mut self, actor: &UserId, user: UserId) -> Result<(), Denial> {
        self.require_super_admin(actor)?;
        self.require_user(&user)?;
        self.super_admins.insert(user);
        Ok(())
    }

    /// Creates a tenant (organization) whose first admin is `admin`. Only a super admin may do this.
    ///
    /// # Errors
    ///
    /// `NotSuperAdmin`, `UnknownPrincipal`, or `AlreadyExists`.
    pub fn create_org(&mut self, actor: &UserId, org: OrgId, admin: &UserId) -> Result<(), Denial> {
        self.require_super_admin(actor)?;
        self.require_user(admin)?;
        if self.orgs.contains_key(&org) {
            return Err(Denial::AlreadyExists);
        }
        self.orgs.insert(
            org,
            Organization {
                members: BTreeMap::from([(admin.clone(), OrgRole::Admin)]),
                features: BTreeMap::new(),
            },
        );
        Ok(())
    }

    /// Turns a feature on or off for a tenant. Only a super admin may do this. A feature that is
    /// off is refused for everyone in the tenant, including super admins.
    ///
    /// # Errors
    ///
    /// `NotSuperAdmin` or `UnknownScope`.
    pub fn set_org_feature(
        &mut self,
        actor: &UserId,
        org: &OrgId,
        feature: FeatureId,
        enabled: bool,
    ) -> Result<(), Denial> {
        let status = if enabled {
            FeatureStatus::Active
        } else {
            FeatureStatus::Disabled
        };
        self.set_org_feature_status(actor, org, feature, status)
    }

    /// Sets the status of a feature for a tenant. Only a super admin may do this.
    ///
    /// # Errors
    ///
    /// `NotSuperAdmin` or `UnknownScope`.
    pub fn set_org_feature_status(
        &mut self,
        actor: &UserId,
        org: &OrgId,
        feature: FeatureId,
        status: FeatureStatus,
    ) -> Result<(), Denial> {
        self.require_super_admin(actor)?;
        let record = self.orgs.get_mut(org).ok_or(Denial::UnknownScope)?;
        match status {
            FeatureStatus::Disabled => {
                record.features.remove(&feature);
            }
            active_or_maintenance => {
                record.features.insert(feature, active_or_maintenance);
            }
        }
        Ok(())
    }

    /// Tenants that `actor` may see, in id order. A super admin sees every tenant; any other user
    /// sees only the tenants they belong to. An unregistered user has no membership and sees none.
    ///
    /// The view has no member list. `your_role` is `None` for a super admin who is not a member
    /// of that tenant. Features that are disabled are not stored, so they never appear here.
    /// Read only: this does not record an audit entry.
    #[must_use]
    pub fn orgs_visible_to(&self, actor: &UserId) -> Vec<OrgView> {
        let super_admin = self.is_super_admin(actor);
        self.orgs
            .iter()
            .filter_map(|(id, record)| {
                let your_role = record.members.get(actor).copied();
                if !super_admin && your_role.is_none() {
                    return None;
                }
                Some(OrgView {
                    id: id.clone(),
                    your_role,
                    features: record
                        .features
                        .iter()
                        .map(|(f, s)| (f.clone(), *s))
                        .collect(),
                })
            })
            .collect()
    }

    /// Whether `actor` may see tenant `org` at all: a super admin, or a member of it.
    fn sees_org(&self, actor: &UserId, org: &OrgId) -> bool {
        self.is_super_admin(actor)
            || self
                .orgs
                .get(org)
                .is_some_and(|record| record.members.contains_key(actor))
    }

    /// Members of `org`. Owner decision (2026-12-01, revocable): every member of an organization
    /// may see the full member list of that organization, and so may a super admin. Anyone else
    /// gets `UnknownScope`, the same answer as for a tenant that does not exist, so a guessed ID
    /// reveals nothing.
    ///
    /// # Errors
    ///
    /// `UnknownScope` when the tenant does not exist or the caller cannot see it.
    pub fn org_members_visible_to(
        &self,
        actor: &UserId,
        org: &OrgId,
    ) -> Result<Vec<(UserId, OrgRole)>, Denial> {
        let record = self.orgs.get(org).ok_or(Denial::UnknownScope)?;
        if !self.sees_org(actor, org) {
            return Err(Denial::UnknownScope);
        }
        Ok(record
            .members
            .iter()
            .map(|(user, role)| (user.clone(), *role))
            .collect())
    }

    /// Workspaces of `org` the caller may see: all of them for a member or a super admin.
    ///
    /// # Errors
    ///
    /// `UnknownScope` when the tenant does not exist or the caller cannot see it.
    pub fn org_workspaces_visible_to(
        &self,
        actor: &UserId,
        org: &OrgId,
    ) -> Result<Vec<WorkspaceId>, Denial> {
        if !self.orgs.contains_key(org) || !self.sees_org(actor, org) {
            return Err(Denial::UnknownScope);
        }
        Ok(self
            .workspaces
            .iter()
            .filter(|(_, workspace)| &workspace.org == org)
            .map(|(id, _)| id.clone())
            .collect())
    }

    /// Projects of workspace `ws` the caller may see. The tenant comes from the stored workspace,
    /// never from the caller. Visibility follows tenant membership, as for workspaces.
    ///
    /// # Errors
    ///
    /// `UnknownScope` when the workspace does not exist or the caller cannot see its tenant.
    pub fn workspace_projects_visible_to(
        &self,
        actor: &UserId,
        ws: &WorkspaceId,
    ) -> Result<Vec<ProjectId>, Denial> {
        let workspace = self.workspaces.get(ws).ok_or(Denial::UnknownScope)?;
        if !self.sees_org(actor, &workspace.org) {
            return Err(Denial::UnknownScope);
        }
        Ok(self
            .projects
            .iter()
            .filter(|(_, project)| &project.workspace == ws)
            .map(|(id, _)| id.clone())
            .collect())
    }

    /// Adds `user` to a tenant with `role`. A super admin or an admin of that tenant may do this.
    /// Adding the same user to several tenants makes them multi-tenant.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, or `UnknownPrincipal`.
    pub fn add_org_member(
        &mut self,
        actor: &UserId,
        org: &OrgId,
        user: UserId,
        role: OrgRole,
    ) -> Result<(), Denial> {
        self.require_user(&user)?;
        let record = self.orgs.get(org).ok_or(Denial::UnknownScope)?;
        if !self.is_super_admin(actor) && record.members.get(actor) != Some(&OrgRole::Admin) {
            return Err(Denial::NotOwner);
        }
        let record = self.orgs.get_mut(org).ok_or(Denial::UnknownScope)?;
        record.members.insert(user, role);
        Ok(())
    }

    /// Creates a workspace in `org`. `owner` must be an admin of that tenant (or a super admin)
    /// and becomes the workspace owner. The built-in roles `owner` (full access), `member`
    /// (edit), and `viewer` (view) are created with it.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, or `AlreadyExists`.
    pub fn create_workspace(
        &mut self,
        ws: WorkspaceId,
        org: &OrgId,
        owner: &UserId,
    ) -> Result<(), Denial> {
        let record = self.orgs.get(org).ok_or(Denial::UnknownScope)?;
        if !self.is_super_admin(owner) && record.members.get(owner) != Some(&OrgRole::Admin) {
            return Err(Denial::NotOwner);
        }
        if self.workspaces.contains_key(&ws) {
            return Err(Denial::AlreadyExists);
        }
        let roles = BTreeMap::from([
            (RoleId::new(ROLE_OWNER), RoleDef::uniform(Level::Full)),
            (RoleId::new(ROLE_MEMBER), RoleDef::uniform(Level::Edit)),
            (RoleId::new(ROLE_VIEWER), RoleDef::uniform(Level::View)),
        ]);
        self.workspaces.insert(
            ws,
            Workspace {
                org: org.clone(),
                owner: owner.clone(),
                roles,
                members: BTreeMap::from([(owner.clone(), RoleId::new(ROLE_OWNER))]),
            },
        );
        Ok(())
    }

    /// Defines or replaces a role in `ws`. The workspace owner, an admin of its tenant, or a
    /// super admin may do this.
    ///
    /// # Errors
    ///
    /// `UnknownScope` or `NotOwner`.
    pub fn define_role(
        &mut self,
        actor: &UserId,
        ws: &WorkspaceId,
        role: RoleId,
        def: RoleDef,
    ) -> Result<(), Denial> {
        self.require_workspace_admin(actor, ws)?;
        let workspace = self.workspaces.get_mut(ws).ok_or(Denial::UnknownScope)?;
        workspace.roles.insert(role, def);
        Ok(())
    }

    /// Gives `user` the role `role` in `ws`. The workspace owner, an admin of its tenant, or a
    /// super admin may do this. The workspace owner keeps admin rights whatever role is assigned.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, `UnknownPrincipal`, or `UnknownRole`.
    pub fn assign_workspace_role(
        &mut self,
        actor: &UserId,
        ws: &WorkspaceId,
        user: UserId,
        role: RoleId,
    ) -> Result<(), Denial> {
        self.require_user(&user)?;
        self.require_workspace_admin(actor, ws)?;
        let workspace = self.workspaces.get(ws).ok_or(Denial::UnknownScope)?;
        // A workspace role needs tenant membership first.
        let in_tenant = self
            .orgs
            .get(&workspace.org)
            .is_some_and(|record| record.members.contains_key(&user));
        if !in_tenant {
            return Err(Denial::NotMember);
        }
        if !workspace.roles.contains_key(&role) {
            return Err(Denial::UnknownRole);
        }
        let workspace = self.workspaces.get_mut(ws).ok_or(Denial::UnknownScope)?;
        workspace.members.insert(user, role);
        Ok(())
    }

    /// Creates a project in `ws`. `creator` must be a workspace member and becomes the project
    /// owner with the `owner` role.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotMember`, or `AlreadyExists`.
    pub fn create_project(
        &mut self,
        project: ProjectId,
        ws: &WorkspaceId,
        creator: &UserId,
    ) -> Result<(), Denial> {
        let workspace = self.workspaces.get(ws).ok_or(Denial::UnknownScope)?;
        if !workspace.members.contains_key(creator) {
            return Err(Denial::NotMember);
        }
        if self.projects.contains_key(&project) {
            return Err(Denial::AlreadyExists);
        }
        self.projects.insert(
            project,
            Project {
                workspace: ws.clone(),
                owner: creator.clone(),
                members: BTreeMap::from([(creator.clone(), RoleId::new(ROLE_OWNER))]),
            },
        );
        Ok(())
    }

    /// Gives `user` the role `role` on `project`. The project owner or a workspace admin may do
    /// this. The user must already be a workspace member and the role must exist in the workspace.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, `NotMember`, or `UnknownRole`.
    pub fn set_project_role(
        &mut self,
        actor: &UserId,
        project: &ProjectId,
        user: UserId,
        role: RoleId,
    ) -> Result<(), Denial> {
        let record = self.projects.get(project).ok_or(Denial::UnknownScope)?;
        let ws = record.workspace.clone();
        if &record.owner != actor {
            self.require_workspace_admin(actor, &ws)?;
        }
        let workspace = self.workspaces.get(&ws).ok_or(Denial::UnknownScope)?;
        if !workspace.members.contains_key(&user) {
            return Err(Denial::NotMember);
        }
        if !workspace.roles.contains_key(&role) {
            return Err(Denial::UnknownRole);
        }
        let record = self.projects.get_mut(project).ok_or(Denial::UnknownScope)?;
        record.members.insert(user, role);
        Ok(())
    }

    /// Registers an agent bound to `project` with the given per-feature grants.
    ///
    /// # Errors
    ///
    /// `UnknownScope` if the project is missing.
    pub fn add_agent(
        &mut self,
        agent: AgentId,
        project: ProjectId,
        grants: BTreeMap<FeatureId, Level>,
    ) -> Result<(), Denial> {
        if !self.projects.contains_key(&project) {
            return Err(Denial::UnknownScope);
        }
        self.agents.insert(
            agent,
            Agent {
                project,
                grants,
                revoked: false,
            },
        );
        Ok(())
    }

    /// Revokes every grant of `agent`. The revocation applies to the next request.
    pub fn revoke_agent(&mut self, agent: &AgentId) {
        if let Some(record) = self.agents.get_mut(agent) {
            record.grants.clear();
            record.revoked = true;
        }
    }

    /// Decides whether `user` reaches `needed` on `feature` in `project`, and records the decision.
    ///
    /// # Errors
    ///
    /// The denial reason when the action is not allowed.
    pub fn authorize_user(
        &mut self,
        user: &UserId,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
    ) -> Result<(), Denial> {
        let decision = self.decide_user(user, project, feature, needed);
        self.record(user.as_str(), project, feature, needed, &decision);
        decision
    }

    /// Decides whether `agent` holds `needed` on `feature` in `project`, and records the decision.
    ///
    /// # Errors
    ///
    /// The denial reason when the action is not allowed.
    pub fn authorize_agent(
        &mut self,
        agent: &AgentId,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
    ) -> Result<(), Denial> {
        let decision = self.decide_agent(agent, project, feature, needed);
        self.record(agent.as_str(), project, feature, needed, &decision);
        decision
    }

    /// Proposes transferring `project` to `to`. Only the current project owner may propose,
    /// and `to` must be a workspace member.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, or `NotMember`.
    pub fn propose_project_transfer(
        &mut self,
        actor: &UserId,
        project: &ProjectId,
        to: UserId,
    ) -> Result<(), Denial> {
        let record = self.projects.get(project).ok_or(Denial::UnknownScope)?;
        if &record.owner != actor {
            return Err(Denial::NotOwner);
        }
        let workspace = self
            .workspaces
            .get(&record.workspace)
            .ok_or(Denial::UnknownScope)?;
        if !workspace.members.contains_key(&to) {
            return Err(Denial::NotMember);
        }
        self.pending_transfers.insert(project.clone(), to);
        Ok(())
    }

    /// Completes a pending project transfer. Only the proposed owner may accept. The previous
    /// owner keeps membership with the `member` role.
    ///
    /// # Errors
    ///
    /// `NoPendingTransfer` if nothing is pending for `actor`.
    pub fn accept_project_transfer(
        &mut self,
        actor: &UserId,
        project: &ProjectId,
    ) -> Result<(), Denial> {
        if self.pending_transfers.get(project) != Some(actor) {
            return Err(Denial::NoPendingTransfer);
        }
        let record = self.projects.get_mut(project).ok_or(Denial::UnknownScope)?;
        let previous = std::mem::replace(&mut record.owner, actor.clone());
        record.members.insert(previous, RoleId::new(ROLE_MEMBER));
        record
            .members
            .insert(actor.clone(), RoleId::new(ROLE_OWNER));
        self.pending_transfers.remove(project);
        Ok(())
    }

    /// Transfers workspace ownership to an admin of the same tenant. Only the current workspace
    /// owner may do it.
    ///
    /// # Errors
    ///
    /// `UnknownScope`, `NotOwner`, or `NotMember` when `to` is not an admin of the tenant.
    pub fn transfer_workspace(
        &mut self,
        actor: &UserId,
        ws: &WorkspaceId,
        to: UserId,
    ) -> Result<(), Denial> {
        let workspace = self.workspaces.get(ws).ok_or(Denial::UnknownScope)?;
        if &workspace.owner != actor {
            return Err(Denial::NotOwner);
        }
        let is_admin = self
            .orgs
            .get(&workspace.org)
            .and_then(|record| record.members.get(&to))
            == Some(&OrgRole::Admin);
        if !is_admin {
            return Err(Denial::NotMember);
        }
        let workspace = self.workspaces.get_mut(ws).ok_or(Denial::UnknownScope)?;
        let previous = std::mem::replace(&mut workspace.owner, to.clone());
        workspace.members.insert(previous, RoleId::new(ROLE_MEMBER));
        workspace.members.insert(to, RoleId::new(ROLE_OWNER));
        Ok(())
    }

    /// The audit trail of every decision, in order.
    #[must_use]
    pub fn audit(&self) -> &[AuditEntry] {
        &self.audit
    }

    fn is_super_admin(&self, user: &UserId) -> bool {
        self.super_admins.contains(user)
    }

    fn require_user(&self, user: &UserId) -> Result<(), Denial> {
        if self.users.contains(user) {
            Ok(())
        } else {
            Err(Denial::UnknownPrincipal)
        }
    }

    fn require_super_admin(&self, actor: &UserId) -> Result<(), Denial> {
        if self.is_super_admin(actor) {
            Ok(())
        } else {
            Err(Denial::NotSuperAdmin)
        }
    }

    /// Super admin, workspace owner, or admin of the workspace's tenant.
    fn require_workspace_admin(&self, actor: &UserId, ws: &WorkspaceId) -> Result<(), Denial> {
        let workspace = self.workspaces.get(ws).ok_or(Denial::UnknownScope)?;
        if self.is_super_admin(actor) || &workspace.owner == actor {
            return Ok(());
        }
        let is_tenant_admin = self
            .orgs
            .get(&workspace.org)
            .and_then(|record| record.members.get(actor))
            == Some(&OrgRole::Admin);
        if is_tenant_admin {
            Ok(())
        } else {
            Err(Denial::NotOwner)
        }
    }

    /// Tenant (organization) that owns `project`, if the project exists.
    fn org_of_project(&self, project: &ProjectId) -> Option<&OrgId> {
        let record = self.projects.get(project)?;
        let workspace = self.workspaces.get(&record.workspace)?;
        Some(&workspace.org)
    }

    /// Effective level of `user` on `feature` in `project`. `None` when the user has no
    /// workspace membership that reaches the project. The project role never exceeds the
    /// workspace role, so the effective level is the lower of the two.
    fn effective_level(
        &self,
        user: &UserId,
        project: &ProjectId,
        feature: &FeatureId,
    ) -> Option<Level> {
        let record = self.projects.get(project)?;
        let workspace = self.workspaces.get(&record.workspace)?;
        let inherited = workspace
            .roles
            .get(workspace.members.get(user)?)?
            .level(feature);
        match record
            .members
            .get(user)
            .and_then(|role| workspace.roles.get(role))
        {
            Some(direct) => Some(direct.level(feature).min(inherited)),
            None => Some(inherited),
        }
    }

    /// Feature gate for a tenant. `disabled` (or no status) refuses everything. `maintenance`
    /// allows reads (`View`) only. `active` allows everything.
    fn feature_gate(
        &self,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
    ) -> Result<(), Denial> {
        let org = self.org_of_project(project).ok_or(Denial::UnknownScope)?;
        let record = self.orgs.get(org).ok_or(Denial::UnknownScope)?;
        match record.features.get(feature) {
            None | Some(FeatureStatus::Disabled) => Err(Denial::FeatureDisabled),
            Some(FeatureStatus::Maintenance) if needed > Level::View => {
                Err(Denial::FeatureInMaintenance)
            }
            Some(FeatureStatus::Maintenance | FeatureStatus::Active) => Ok(()),
        }
    }

    fn decide_user(
        &self,
        user: &UserId,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
    ) -> Result<(), Denial> {
        self.require_user(user)?;
        if !self.projects.contains_key(project) {
            return Err(Denial::UnknownScope);
        }
        self.feature_gate(project, feature, needed)?;
        if self.is_super_admin(user) {
            return Ok(());
        }
        let level = self
            .effective_level(user, project, feature)
            .ok_or(Denial::NotMember)?;
        if level < needed {
            return Err(Denial::InsufficientLevel);
        }
        Ok(())
    }

    fn decide_agent(
        &self,
        agent: &AgentId,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
    ) -> Result<(), Denial> {
        let record = self.agents.get(agent).ok_or(Denial::UnknownPrincipal)?;
        if &record.project != project {
            return Err(Denial::WrongProject);
        }
        if record.revoked {
            return Err(Denial::Revoked);
        }
        self.feature_gate(project, feature, needed)?;
        let level = record.grants.get(feature).copied().unwrap_or(Level::None);
        if level < needed {
            return Err(Denial::NoGrant);
        }
        Ok(())
    }

    fn record(
        &mut self,
        principal: &str,
        project: &ProjectId,
        feature: &FeatureId,
        needed: Level,
        decision: &Result<(), Denial>,
    ) {
        self.audit.push(AuditEntry {
            principal: principal.to_owned(),
            project: project.as_str().to_owned(),
            feature: feature.as_str().to_owned(),
            needed,
            allowed: decision.is_ok(),
            reason: decision.as_ref().err().cloned(),
        });
    }
}

#[cfg(test)]
#[path = "tenancy_test.rs"]
mod tenancy_test;
