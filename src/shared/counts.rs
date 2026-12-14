//! Work counters for scalar paths, bundles and light transport.
#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct Counts {
    pub(crate) bundles: u64,
    pub(crate) volume_tests: u64,
    pub(crate) searches: u64,
    pub(crate) secondary: u64,
    pub(crate) curved: u64,
    pub(crate) plane: u64,
    pub(crate) constant: u64,
    pub(crate) reflected_masks: u64,
    pub(crate) shared_secondary: u64,
    pub(crate) collisions: u64,
    pub(crate) light_lookups: u64,
    pub(crate) integrations: u64,
    pub(crate) integrated_cells: u64,
    pub(crate) transfer_hits: u64,
    pub(crate) grid_walks: u64,
    pub(crate) grid_jumps: u64,
    pub(crate) primary_lists: u64,
    pub(crate) secondary_lists: u64,
}

impl Counts {
    pub(crate) fn merge(mut self, rhs: Self) -> Self {
        self.bundles += rhs.bundles;
        self.volume_tests += rhs.volume_tests;
        self.searches += rhs.searches;
        self.secondary += rhs.secondary;
        self.curved += rhs.curved;
        self.plane += rhs.plane;
        self.constant += rhs.constant;
        self.reflected_masks += rhs.reflected_masks;
        self.shared_secondary += rhs.shared_secondary;
        self.collisions += rhs.collisions;
        self.light_lookups += rhs.light_lookups;
        self.integrations += rhs.integrations;
        self.integrated_cells += rhs.integrated_cells;
        self.transfer_hits += rhs.transfer_hits;
        self.grid_walks += rhs.grid_walks;
        self.grid_jumps += rhs.grid_jumps;
        self.primary_lists += rhs.primary_lists;
        self.secondary_lists += rhs.secondary_lists;
        self
    }
}
