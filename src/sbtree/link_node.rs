#[derive(Clone)]
pub struct Node<T> {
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

#[derive(PartialEq, Eq)]
pub struct NodeLink<T>(Option<std::ptr::NonNull<Node<T>>>);

impl<T> NodeLink<T> {
    pub fn new() -> Self {
        Self(None)
    }
    pub fn from_node(value: Node<T>) -> Self {
        let ptr = Box::into_non_null(Box::new(value));
        Self(Some(ptr))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
    pub fn as_ref<'a>(&self) -> Option<&'a Node<T>> {
        self.0.as_ref().map(|item| unsafe { item.as_ref() })
    }
    pub fn as_mut<'a>(&mut self) -> Option<&'a mut Node<T>> {
        self.0.as_ref().map(|item| unsafe { item.clone().as_mut() })
    }
    pub fn take(&mut self) -> Option<Node<T>> {
        if let Some(node) = self.0.take() {
            let value = unsafe { node.read() };
            unsafe {
                node.drop_in_place();
            }
            Some(value)
        } else {
            None
        }
    }
}
impl<T> Clone for NodeLink<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T> Default for NodeLink<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T> Drop for NodeLink<T> {
    fn drop(&mut self) {
        self.take();
    }
}
