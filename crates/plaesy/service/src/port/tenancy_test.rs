use super::tenancy::TenancyRepository;
use plaesy_domain_identity::tenancy::{Tenancy, UserId};

#[derive(Debug)]
struct TestError;

impl std::fmt::Display for TestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("test error")
    }
}

impl std::error::Error for TestError {}

#[derive(Default)]
struct MemoryTenancy {
    state: Tenancy,
}

impl TenancyRepository for MemoryTenancy {
    type Error = TestError;

    fn load(&mut self) -> Result<Tenancy, Self::Error> {
        Ok(Tenancy::from_snapshot(self.state.snapshot()))
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), Self::Error> {
        self.state = Tenancy::from_snapshot(tenancy.snapshot());
        Ok(())
    }
}

#[test]
fn tenancy_repository_port_round_trips_without_storage_types() {
    let mut repository = MemoryTenancy::default();
    let mut tenancy = Tenancy::new();
    tenancy.register_user(UserId::new("alice"));

    repository.save(&tenancy).expect("save through port");
    assert_eq!(
        repository.load().expect("load through port").snapshot(),
        tenancy.snapshot()
    );
}
