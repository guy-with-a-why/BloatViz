pub(crate) mod map;

use std::{
    iter::FusedIterator,
    marker::PhantomData,
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::util::DebugIgnore;

static TREE_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone)]
pub(crate) struct Arena<T, State> {
    nodes: Vec<Node<T>>,
    tree_id: usize,
    root_children: Vec<usize>,
    _state: DebugIgnore<PhantomData<State>>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    tree: usize,
    index: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct Node<T> {
    data: T,
    parent: Option<usize>,
    children: Vec<usize>,
    id: NodeId,
}

impl<T> Arena<T, Dynamic> {
    pub(crate) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            tree_id: Self::new_tree_id(),
            root_children: Vec::new(),
            _state: DebugIgnore(PhantomData),
        }
    }

    fn get_new_id(&self) -> NodeId {
        NodeId {
            tree: self.tree_id,
            index: self.len(),
        }
    }

    pub(crate) fn add(&mut self, data: T, parent: Option<NodeId>) -> NodeId {
        let id = self.get_new_id();
        let parent = if let Some(parent) = parent {
            self.assert_is_own_id(parent);
            self.nodes[parent.index].children.push(id.index);
            Some(parent.index)
        } else {
            self.root_children.push(id.index);
            None
        };

        let node = Node {
            data,
            parent,
            children: Vec::new(),
            id,
        };
        self.nodes.push(node);
        assert_eq!(self.nodes.last().expect("node has just been added").id, id);
        assert_eq!(self.get(id).id, id);
        id
    }
}

impl<T, S> Arena<T, S> {
    pub(crate) fn freeze(self) -> Arena<T, Frozen> {
        Arena {
            nodes: self.nodes,
            tree_id: self.tree_id,
            root_children: self.root_children,
            _state: DebugIgnore(PhantomData),
        }
    }

    fn new_tree_id() -> usize {
        TREE_COUNTER.fetch_add(1, Ordering::SeqCst)
    }

    pub(crate) fn as_ref(&self) -> Arena<&T, Frozen> {
        let nodes = self
            .nodes
            .iter()
            .map(|n| Node {
                data: &n.data,
                parent: n.parent,
                children: n.children.clone(),
                id: n.id,
            })
            .collect();
        Arena {
            nodes,
            tree_id: self.tree_id,
            root_children: self.root_children.clone(),
            _state: DebugIgnore(PhantomData),
        }
    }

    pub(crate) fn map<U>(self, mut f: impl FnMut(NodeId, T) -> U) -> Arena<U, S> {
        let nodes = self
            .nodes
            .into_iter()
            .map(|n| Node {
                data: f(n.id, n.data),
                parent: n.parent,
                children: n.children,
                id: n.id,
            })
            .collect();
        Arena {
            nodes,
            tree_id: self.tree_id,
            root_children: self.root_children,
            _state: DebugIgnore(PhantomData),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    fn is_own_id(&self, id: NodeId) -> bool {
        id.tree == self.tree_id && id.index < self.nodes.len()
    }

    fn assert_is_own_id(&self, id: NodeId) {
        assert!(self.is_own_id(id));
    }

    pub(crate) fn root_nodes(&self) -> impl ExactSizeIterator<Item = &Node<T>> + FusedIterator {
        self.root_children.iter().map(|i| &self.nodes[*i])
    }

    pub(crate) fn get(&self, id: NodeId) -> &Node<T> {
        self.assert_is_own_id(id);
        self.nodes.get(id.index).expect("id is valid")
    }

    pub(crate) fn get_mut(&mut self, id: NodeId) -> &mut Node<T> {
        self.assert_is_own_id(id);
        self.nodes.get_mut(id.index).expect("id is valid")
    }

    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = &Node<T>> + FusedIterator {
        self.nodes.iter()
    }

    pub(crate) fn iter_mut(
        &mut self,
    ) -> impl ExactSizeIterator<Item = &mut Node<T>> + FusedIterator {
        self.nodes.iter_mut()
    }

    pub(crate) fn ancestors(
        &self,
        id: NodeId,
    ) -> impl ExactSizeIterator<Item = &Node<T>> + FusedIterator {
        let mut current = self.get(id);
        let mut out = vec![current];

        while let Some(parent) = current.parent {
            current = &self.nodes[parent];
            out.push(current);
        }

        out.into_iter()
    }

    pub(crate) fn children(&self, id: NodeId) -> impl Iterator<Item = &Node<T>> {
        let node = self.get(id);
        node.children.iter().map(|i| &self.nodes[*i])
    }

    pub(crate) fn descendants(&self, id: NodeId) -> impl Iterator<Item = &Node<T>> {
        let mut out = Vec::new();
        let mut queue = vec![self.get(id)];
        while let Some(next) = queue.pop() {
            out.push(next);
            queue.extend(self.children(next.id()));
        }
        out.into_iter()
    }
}

impl<T> Node<T> {
    pub(crate) fn id(&self) -> NodeId {
        self.id
    }

    pub(crate) fn data(&self) -> &T {
        &self.data
    }

    pub(crate) fn data_mut(&mut self) -> &mut T {
        &mut self.data
    }
}

impl NodeId {
    pub(crate) fn as_index(&self) -> usize {
        self.index
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Dynamic;
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frozen;
