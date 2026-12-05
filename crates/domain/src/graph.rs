// SPDX-License-Identifier: LicenseRef-Proprietary
//! The task graph: an undertaking's tasks and the two kinds of edge between
//! them.
//! Tasks and edges are only ever added, and the edges never form a cycle.

use crate::task::Task;

/// A task's name inside one graph. The first task added has the smallest
/// name, and each later task a larger one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(usize);

impl TaskId {
    /// The name as a number, for a store to keep: 0 for the first task added
    /// to a graph, and one more for each later task.
    #[must_use]
    pub fn number(self) -> u64 {
        u64::try_from(self.0).unwrap_or(u64::MAX)
    }

    /// The name with this number, as a store gives it back. Whether a graph
    /// has a task of this name is for the graph to say.
    #[must_use]
    pub fn numbered(number: u64) -> TaskId {
        TaskId(usize::try_from(number).unwrap_or(usize::MAX))
    }
}

/// The kind of an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// From a smaller task to the larger one it came from.
    PartOf,
    /// From a task to the task whose result it needs.
    WaitsOn,
}

/// Why the graph refused an edge. When several reasons hold, the graph gives
/// the first of them in the order written here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadEdge {
    /// The graph has no task of this name. The edge's start comes first.
    Unknown(TaskId),
    /// The edge starts and ends at one task.
    Itself,
    /// The graph already has this edge, of this kind.
    Twice,
    /// The task is already part of a larger task.
    SecondLarger,
    /// The edge would close a cycle. Edges of both kinds count together, each
    /// followed from its start to its end.
    Cycle,
}

/// A graph as one value, kept so that a retraction can put it back exactly
/// (`TASK-retract`). Only [`Graph::snapshot`] makes one, [`Graph::restore`]
/// puts all of it back, and [`Snapshot::stands_as`] compares the part of it
/// that one change touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    tasks: Vec<Task>,
    edges: Vec<(TaskId, Edge, TaskId)>,
}

impl Snapshot {
    /// Whether `graph`, at `id`, stands as it stood in this snapshot: the same
    /// task, and the same edges of either kind at that task. An edge to or
    /// from a task this snapshot does not have is not the same edge.
    #[must_use]
    pub fn stands_as(&self, graph: &Graph, id: TaskId) -> bool {
        self.tasks.get(id.0) == graph.task(id) && at(&self.edges, id) == at(&graph.edges, id)
    }
}

/// The edges of either kind at `id`, in order.
fn at(edges: &[(TaskId, Edge, TaskId)], id: TaskId) -> Vec<(TaskId, Edge, TaskId)> {
    edges
        .iter()
        .filter(|e| e.0 == id || e.2 == id)
        .copied()
        .collect()
}

/// One undertaking's tasks and edges.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    tasks: Vec<Task>,
    edges: Vec<(TaskId, Edge, TaskId)>,
}

impl Graph {
    /// A graph with no task.
    #[must_use]
    pub fn new() -> Graph {
        Graph::default()
    }

    /// Adds a task and gives its name.
    pub fn add(&mut self, task: Task) -> TaskId {
        self.tasks.push(task);
        TaskId(self.tasks.len() - 1)
    }

    /// The task of this name, if the graph has one.
    #[must_use]
    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(id.0)
    }

    /// The task of this name, to change it.
    pub fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.get_mut(id.0)
    }

    /// The graph as one value, to put back with [`Graph::restore`] when the
    /// person retracts an entry (`TASK-retract`).
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            tasks: self.tasks.clone(),
            edges: self.edges.clone(),
        }
    }

    /// Puts back the tasks and edges of `snapshot`, in place of every task and
    /// edge this graph has.
    pub fn restore(&mut self, snapshot: &Snapshot) {
        self.tasks.clone_from(&snapshot.tasks);
        self.edges.clone_from(&snapshot.edges);
    }

    /// Every task's name, in the order added.
    #[must_use]
    pub fn ids(&self) -> Vec<TaskId> {
        (0..self.tasks.len()).map(TaskId).collect()
    }

    /// Adds an edge of `kind` from `from` to `to`. A refused edge changes
    /// nothing.
    pub fn link(&mut self, from: TaskId, kind: Edge, to: TaskId) -> Result<(), BadEdge> {
        for id in [from, to] {
            if self.task(id).is_none() {
                return Err(BadEdge::Unknown(id));
            }
        }
        if from == to {
            return Err(BadEdge::Itself);
        }
        if self.edges.contains(&(from, kind, to)) {
            return Err(BadEdge::Twice);
        }
        if kind == Edge::PartOf && self.larger(from).is_some() {
            return Err(BadEdge::SecondLarger);
        }
        if self.reaches(to, from) {
            return Err(BadEdge::Cycle);
        }
        self.edges.push((from, kind, to));
        Ok(())
    }

    /// Whether a path of edges of either kind leads from `start` to `goal`.
    fn reaches(&self, start: TaskId, goal: TaskId) -> bool {
        let mut seen = vec![false; self.tasks.len()];
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            if at == goal {
                return true;
            }
            if !seen[at.0] {
                seen[at.0] = true;
                stack.extend(self.edges.iter().filter(|e| e.0 == at).map(|e| e.2));
            }
        }
        false
    }

    /// The ends of the edges of `kind` that start at `id`, in order.
    fn ends(&self, id: TaskId, kind: Edge) -> Vec<TaskId> {
        let edges = self.edges.iter();
        edges
            .filter(|e| e.0 == id && e.1 == kind)
            .map(|e| e.2)
            .collect()
    }

    /// The starts of the edges of `kind` that end at `id`, in order.
    fn starts(&self, id: TaskId, kind: Edge) -> Vec<TaskId> {
        let edges = self.edges.iter();
        edges
            .filter(|e| e.2 == id && e.1 == kind)
            .map(|e| e.0)
            .collect()
    }

    /// The larger task that `id` is part of, if any.
    #[must_use]
    pub fn larger(&self, id: TaskId) -> Option<TaskId> {
        self.ends(id, Edge::PartOf).first().copied()
    }

    /// The tasks that are part of `id`, in the order linked.
    #[must_use]
    pub fn parts(&self, id: TaskId) -> Vec<TaskId> {
        self.starts(id, Edge::PartOf)
    }

    /// The tasks whose results `id` needs, in the order linked.
    #[must_use]
    pub fn waits_on(&self, id: TaskId) -> Vec<TaskId> {
        self.ends(id, Edge::WaitsOn)
    }

    /// The tasks that need the result of `id` directly, in the order linked.
    #[must_use]
    pub fn waiting_on(&self, id: TaskId) -> Vec<TaskId> {
        self.starts(id, Edge::WaitsOn)
    }
}
