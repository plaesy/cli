//! Port for the shared tenancy system of record.

use plaesy_domain_identity::tenancy::Tenancy;

/// Persistence boundary for tenancy state.
pub trait TenancyRepository {
    /// Adapter-specific failure type.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Loads the complete tenancy state.
    fn load(&mut self) -> Result<Tenancy, Self::Error>;

    /// Replaces mutable tenancy state while preserving adapter-defined append-only audit data.
    fn save(&mut self, tenancy: &Tenancy) -> Result<(), Self::Error>;
}
