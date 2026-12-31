//! The operations of the projects that use the network, such as a push: one at a time for each project, in the order of
//! the clicks.

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::collections::btree_map::Entry;

use gitkree_core::paths::ProjectPath;

use crate::worker::Request;

/// project -> the operations that wait. A project with an operation in progress has a queue, also an empty one.
#[derive(Default)]
pub(crate) struct NetworkQueues(BTreeMap<ProjectPath, VecDeque<Request>>);

impl NetworkQueues {
    /// Adds an operation of the project. It gives the operation back when it can start now.
    pub(crate) fn add(
        &mut self,
        project: ProjectPath,
        operation: Request,
    ) -> Option<Request> {
        match self.0.entry(project) {
            Entry::Occupied(mut queue) => {
                queue.get_mut().push_back(operation);
                return None;
            }
            Entry::Vacant(free) => {
                free.insert(VecDeque::new());
                return Some(operation);
            }
        }
    }

    /// Ends the operation in progress of the project, and gives the next one to start.
    pub(crate) fn end(
        &mut self,
        project: &ProjectPath,
    ) -> Option<Request> {
        let next = self.0.get_mut(project).and_then(VecDeque::pop_front);
        if next.is_none() {
            self.0.remove(project);
        }
        return next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_menu::tests::branch_name;
    use crate::worker::Trigger;

    #[test]
    fn the_operations_of_a_project_run_in_order_and_the_projects_do_not_wait_for_each_other() {
        let [shop, other] = ["/wt/shop", "/wt/other"].map(ProjectPath::new);
        let push = |name: &str| return Request::Push(shop.clone(), branch_name(name));
        let mut queues = NetworkQueues::default();
        let first = queues.add(shop.clone(), push("feat/login"));
        assert_eq!(first, Some(push("feat/login")));
        for name in ["feat/cart", "fix/typo", "feat/cart"] {
            assert_eq!(
                queues.add(shop.clone(), push(name)),
                None
            );
        }
        let fetch = || return Request::Fetch(other.clone(), Trigger::Timer);
        assert_eq!(
            queues.add(other.clone(), fetch()),
            Some(fetch())
        );
        for name in ["feat/cart", "fix/typo", "feat/cart"] {
            assert_eq!(queues.end(&shop), Some(push(name)));
        }
        assert_eq!(queues.end(&shop), None);
        let again = queues.add(shop.clone(), push("fix/typo"));
        assert_eq!(
            again,
            Some(push("fix/typo")),
            "the queue is free"
        );
    }
}
