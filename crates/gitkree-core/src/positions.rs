//! The positions in the lists of a snapshot, each list with its type: the compiler refuses the position of a
//! commit in the place of the one of a worktree.

/// Writes the type of a position in a list.
macro_rules! position {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(usize);

        impl $name {
            #[must_use = "it only reads a value"]
            pub const fn get(self) -> usize {
                return self.0;
            }

            #[must_use = "it only makes a value"]
            pub const fn new(position: usize) -> Self {
                return Self(position);
            }
        }
    };
}

position! {
    /// A color of the branches. The palette starts again after its last color.
    ColorIndex
}

position! {
    /// A commit in `RepoSnapshot::commits`.
    CommitIndex
}

position! {
    /// An item in `RepoSnapshot::items`.
    ItemIndex
}

position! {
    /// A lane (column) of the graph.
    LaneIndex
}

position! {
    /// A row of the graph: the uncommitted changes are before the commits.
    RowIndex
}

position! {
    /// A worktree in `RepoSnapshot::worktrees`.
    WorktreeIndex
}

impl WorktreeIndex {
    /// The main worktree is the first one.
    pub const MAIN: Self = Self(0);
}
