use std::{fmt::Debug, marker::PhantomData};

#[derive(Debug, Clone)]
pub(super) struct Node<T> {
    pub next: NodeLink<T>,
    pub prev: NodeLink<T>,
    pub value: T,
}

impl<T> Node<T> {
    fn new(value: T) -> Self {
        Self {
            next: NodeLink::new(),
            prev: NodeLink::new(),
            value,
        }
    }
}
impl<T> From<T> for Node<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

pub(super) type NodeLink<T> = Link<Node<T>>;

impl<T> Link<Node<T>> {
    pub fn get_prev(&self) -> Option<NodeLink<T>> {
        self.as_ref().and_then(|item| {
            if item.prev.is_empty() {
                return None;
            }
            Some(item.prev.clone())
        })
    }
    pub fn get_next(&self) -> Option<NodeLink<T>> {
        self.as_ref().and_then(|item| {
            if item.next.is_empty() {
                return None;
            }
            Some(item.next.clone())
        })
    }
}

pub struct Link<T> {
    link: Option<std::ptr::NonNull<T>>,
    _invariant: PhantomData<*mut T>,
}

impl<T> Link<T> {
    pub fn new() -> Self {
        Self {
            link: None,
            _invariant: PhantomData,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.link.is_none()
    }
    pub fn as_ref<'a>(&self) -> Option<&'a T> {
        self.link.as_ref().map(|item| unsafe { item.as_ref() })
    }
    pub fn as_mut<'a>(&mut self) -> Option<&'a mut T> {
        self.link.as_mut().map(|item| unsafe { item.as_mut() })
    }
    pub fn take(&mut self) -> Option<T> {
        self.link
            .take()
            .map(|item| Box::take(unsafe { Box::from_non_null(item) }).0)
    }
}
impl<T> Debug for Link<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.link)
    }
}
impl<T> Clone for Link<T> {
    fn clone(&self) -> Self {
        Self {
            link: self.link,
            _invariant: PhantomData,
        }
    }
}
impl<T> Default for Link<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T> Eq for Link<T> {}
impl<T> PartialEq for Link<T> {
    fn eq(&self, other: &Self) -> bool {
        self.link == other.link
    }
}
impl<T> From<T> for Link<T> {
    fn from(value: T) -> Self {
        let ptr = Box::into_non_null(Box::new(value));
        Self {
            link: Some(ptr),
            _invariant: PhantomData,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link() {
        let mut link;
        {
            let mut link_a = NodeLink::from(Node::from(5));

            if let Some(node) = link_a.as_mut() {
                node.next = NodeLink::from(Node::from(6));
            }
            link = link_a.clone();
            drop(link_a);
        }
        assert_eq!(
            link.as_ref().and_then(|item| item
                .next
                .as_ref()
                .as_ref()
                .map(|item| item.value.clone())),
            Some(6)
        );
        // A link never frees its node by itself.
        let mut next = link.take().unwrap().next;
        assert_eq!(next.take().map(|item| item.value), Some(6));
    }
}
