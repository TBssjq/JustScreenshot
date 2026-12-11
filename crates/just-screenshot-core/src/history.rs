//! 通用撤销/重做栈。
//!
//! 语义：`commit(before)` 保存「本次修改之前」的快照；`undo(&current)` 把当前状态
//! 推入 redo 并返回上一个快照。一次完整拖拽只 commit 一次，符合截图工具的操作直觉。

#[derive(Clone, Debug)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    limit: usize,
}

impl<T: Clone> History<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: limit.max(1),
        }
    }

    pub fn commit(&mut self, before: T) {
        self.undo.push(before);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 按值接收当前快照，直接放进 redo 栈，避免调用方 snapshot 后再 clone 一次。
    pub fn undo(&mut self, current: T) -> Option<T> {
        let previous = self.undo.pop()?;
        self.redo.push(current);
        Some(previous)
    }

    /// 按值接收当前快照，直接放进 undo 栈。
    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

impl<T: Clone> Default for History<T> {
    fn default() -> Self {
        Self::new(64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_restores_snapshots() {
        let mut h: History<Vec<i32>> = History::new(10);
        let mut state = vec![];
        h.commit(state.clone()); // 修改前：空
        state.push(1);
        h.commit(state.clone()); // 修改前：[1]
        state.push(2);

        state = h.undo(state).unwrap();
        assert_eq!(state, vec![1]);
        state = h.undo(state).unwrap();
        assert_eq!(state, vec![]);
        assert!(h.undo(state.clone()).is_none());

        state = h.redo(state).unwrap();
        assert_eq!(state, vec![1]);
        state = h.redo(state).unwrap();
        // 两次 undo 之前的状态是 [1, 2]，重做到头应完整恢复它。
        assert_eq!(state, vec![1, 2]);
    }

    #[test]
    fn new_commit_invalidates_redo_branch() {
        let mut h: History<i32> = History::new(10);
        h.commit(0);
        let _ = h.undo(1);
        assert!(h.can_redo());
        h.commit(1);
        assert!(!h.can_redo());
    }

    #[test]
    fn limit_caps_memory_usage() {
        let mut h: History<usize> = History::new(3);
        for i in 0..10 {
            h.commit(i);
        }
        assert_eq!(h.undo_len(), 3);
    }
}
