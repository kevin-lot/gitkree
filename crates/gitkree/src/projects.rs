//! The projects that the app shows: each one loads, has an error, or has a snapshot of its repository.

use std::collections::BTreeMap;
use std::rc::Rc;

use gitkree_core::git::LoadError;
use gitkree_core::git::RepoSnapshot;

use crate::loaded::Loaded;
use gitkree_core::paths::ProjectPath;

#[derive(Default)]
pub(crate) struct Projects {
    /// A snapshot does not change: a new one takes its place. A panel shares it with the list during its frame.
    loaded: BTreeMap<ProjectPath, Loaded<Rc<RepoSnapshot>, LoadError>>,
}

impl Projects {
    pub(crate) fn get(
        &self,
        path: &ProjectPath,
    ) -> Option<&Loaded<Rc<RepoSnapshot>, LoadError>> {
        return self.loaded.get(path);
    }

    /// Keeps the snapshot or the error of a load.
    pub(crate) fn receive(
        &mut self,
        path: ProjectPath,
        result: Result<Box<RepoSnapshot>, LoadError>,
    ) {
        self.loaded.insert(path, Loaded::of(result.map(Rc::from)));
    }

    pub(crate) fn remove(
        &mut self,
        path: &ProjectPath,
    ) {
        self.loaded.remove(path);
    }

    /// The snapshot of a project, when the worker read it.
    pub(crate) fn snapshot(
        &self,
        path: &ProjectPath,
    ) -> Option<&Rc<RepoSnapshot>> {
        return self.get(path).and_then(Loaded::ready);
    }

    /// A project that the worker reads again keeps its snapshot until the new one.
    pub(crate) fn start(
        &mut self,
        path: ProjectPath,
    ) {
        self.loaded.entry(path).or_insert(Loaded::Loading);
    }
}

/// The name that the snapshot gives, or the folder of a project that has none.
pub(crate) fn name(
    path: &ProjectPath,
    state: Option<&Loaded<Rc<RepoSnapshot>, LoadError>>,
) -> String {
    return state.and_then(Loaded::ready).map_or_else(
        || {
            return path
                .as_path()
                .file_name()
                .map_or_default(|folder| return folder.to_string_lossy().into_owned());
        },
        |snap| return snap.name.clone(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_menu;

    #[test]
    fn a_project_keeps_its_snapshot_during_the_next_load() {
        let path = &ProjectPath::new("/wt/shop");
        let mut projects = Projects::default();
        assert!(projects.get(path).is_none());
        projects.start(path.clone());
        assert!(matches!(
            projects.get(path),
            Some(Loaded::Loading)
        ));
        assert!(projects.snapshot(path).is_none());
        let snap = Box::new(commit_menu::tests::snapshot());
        projects.receive(path.clone(), Ok(snap));
        projects.start(path.clone());
        assert!(projects.snapshot(path).is_some());
        projects.receive(
            path.clone(),
            Err(LoadError::NoMainWorktree),
        );
        assert!(projects.snapshot(path).is_none());
        assert!(projects.get(path).is_some_and(Loaded::is_error));
        projects.remove(path);
        assert!(projects.get(path).is_none());
    }
}
