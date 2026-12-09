//! 窗格和里面的播放内容。不关心内容是什么，也不负责显示。

use std::collections::HashMap;

use blm_layout::{Layout, LayoutError, Pane, PaneId, Preset, Side};

/// 布局和每个窗格的内容。任何操作都不会丢掉内容，除非调用方取走。
pub(crate) struct Panes<T> {
    layout: Layout,
    contents: HashMap<PaneId, T>,

    /// 独占整个窗口的窗格。
    solo: Option<PaneId>,
}

impl<T> Panes<T> {
    pub(crate) fn new(preset: Preset) -> Self {
        Self {
            layout: Layout::preset(preset),
            contents: HashMap::new(),
            solo: None,
        }
    }

    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    pub(crate) fn get(&self, pane: PaneId) -> Option<&T> {
        self.contents.get(&pane)
    }

    pub(crate) fn get_mut(&mut self, pane: PaneId) -> Option<&mut T> {
        self.contents.get_mut(&pane)
    }

    pub(crate) fn contents_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.contents.values_mut()
    }

    /// 找到内容符合条件的窗格。
    pub(crate) fn find(&self, matches: impl Fn(&T) -> bool) -> Option<PaneId> {
        self.contents
            .iter()
            .find(|(_, content)| matches(content))
            .map(|(pane, _)| *pane)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    pub(crate) fn solo(&self) -> Option<PaneId> {
        self.solo
    }

    /// 让窗格独占整个窗口，已经独占时还原。空窗格不能独占。
    pub(crate) fn toggle_solo(&mut self, pane: PaneId) {
        self.solo = if self.solo == Some(pane) || !self.contents.contains_key(&pane) {
            None
        } else {
            Some(pane)
        };
    }

    pub(crate) fn leave_solo(&mut self) {
        self.solo = None;
    }

    /// 找一个可以放新内容的空窗格：优先用 `preferred`，没有空窗格时切分最大的一个。
    ///
    /// `size` 是整个布局的宽高，用来决定往哪边切。
    ///
    /// # Errors
    ///
    /// 已满 12 个并且都有内容时返回 `Full`。
    pub(crate) fn vacancy(
        &mut self,
        preferred: Option<PaneId>,
        size: (f32, f32),
    ) -> Result<PaneId, LayoutError> {
        let empty = preferred
            .filter(|pane| self.is_vacant(*pane))
            .or_else(|| self.first_vacant());
        if let Some(pane) = empty {
            return Ok(pane);
        }

        let (pane, side) = self
            .layout
            .largest(size.0, size.1)
            .ok_or(LayoutError::Invalid)?;

        self.layout.split(pane, side)
    }

    /// 放入内容，返回原来的内容。
    pub(crate) fn put(&mut self, pane: PaneId, content: T) -> Option<T> {
        self.contents.insert(pane, content)
    }

    /// 取走内容，窗格变空。
    pub(crate) fn take(&mut self, pane: PaneId) -> Option<T> {
        if self.solo == Some(pane) {
            self.solo = None;
        }

        self.contents.remove(&pane)
    }

    /// 在一侧切出空窗格。
    pub(crate) fn split(&mut self, pane: PaneId, side: Side) -> Result<PaneId, LayoutError> {
        self.layout.split(pane, side)
    }

    /// 向一侧扩大，只占用空窗格。
    pub(crate) fn grow(&mut self, pane: PaneId, side: Side) -> Result<(), LayoutError> {
        let contents = &self.contents;
        self.layout
            .grow(pane, side, |pane| !contents.contains_key(&pane))?;

        Ok(())
    }

    pub(crate) fn can_grow(&self, pane: PaneId, side: Side) -> bool {
        self.layout
            .can_grow(pane, side, |pane| self.is_vacant(pane))
    }

    /// 删除空窗格，由相邻窗格补上。
    pub(crate) fn remove(&mut self, pane: PaneId) -> Result<(), LayoutError> {
        if self.contents.contains_key(&pane) {
            return Err(LayoutError::Blocked);
        }

        self.layout.remove(pane)
    }

    pub(crate) fn can_remove(&self, pane: PaneId) -> bool {
        self.is_vacant(pane) && self.layout.can_remove(pane)
    }

    /// 换成预设布局，内容按原来的顺序放入。返回放不下的内容。
    pub(crate) fn apply(&mut self, preset: Preset) -> Vec<T> {
        let mut contents: Vec<_> = self
            .reading_order()
            .into_iter()
            .filter_map(|pane| self.contents.remove(&pane))
            .collect();
        self.layout = Layout::preset(preset);
        self.solo = None;

        let vacancies = self.reading_order();
        let excess = contents.split_off(contents.len().min(vacancies.len()));
        self.contents = vacancies.into_iter().zip(contents).collect();

        excess
    }

    fn is_vacant(&self, pane: PaneId) -> bool {
        self.layout.rect(pane).is_some() && !self.contents.contains_key(&pane)
    }

    fn first_vacant(&self) -> Option<PaneId> {
        self.reading_order()
            .into_iter()
            .find(|pane| self.is_vacant(*pane))
    }

    /// 从上到下、从左到右排列窗格。
    fn reading_order(&self) -> Vec<PaneId> {
        let mut panes: Vec<_> = self.layout.panes().iter().collect();
        panes.sort_by_key(|pane| (pane.area().row, pane.area().column));

        panes.into_iter().map(Pane::id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (1600.0, 900.0);

    /// 依次放入编号，没有空窗格时切分。
    fn filled(preset: Preset, count: u32) -> Panes<u32> {
        let mut panes = Panes::new(preset);
        for number in 0..count {
            let pane = panes.vacancy(None, SIZE).unwrap();
            assert_eq!(panes.put(pane, number), None);
        }

        panes
    }

    fn in_order(panes: &Panes<u32>) -> Vec<Option<u32>> {
        panes
            .reading_order()
            .into_iter()
            .map(|pane| panes.get(pane).copied())
            .collect()
    }

    #[test]
    fn vacancy_prefers_the_requested_empty_pane() {
        let mut panes = filled(Preset::Four, 1);
        let last = panes.reading_order()[3];
        assert_eq!(panes.vacancy(Some(last), SIZE), Ok(last));
    }

    #[test]
    fn vacancy_never_returns_an_occupied_pane() {
        let mut panes = filled(Preset::Four, 1);
        let first = panes.reading_order()[0];
        assert_ne!(panes.vacancy(Some(first), SIZE), Ok(first));
    }

    #[test]
    fn vacancy_splits_when_every_pane_is_occupied() {
        let mut panes = filled(Preset::One, 1);
        panes.vacancy(None, SIZE).unwrap();
        assert_eq!(in_order(&panes), [Some(0), None]);
    }

    #[test]
    fn vacancy_fails_when_twelve_panes_are_occupied() {
        let mut panes = filled(Preset::Twelve, 12);
        assert_eq!(panes.vacancy(None, SIZE), Err(LayoutError::Full));
    }

    #[test]
    fn smaller_preset_returns_the_excess() {
        let mut panes = filled(Preset::Six, 6);
        assert_eq!(panes.apply(Preset::Four), [4, 5]);
    }

    #[test]
    fn larger_preset_keeps_the_order() {
        let mut panes = filled(Preset::Four, 4);
        panes.apply(Preset::Six);
        assert_eq!(
            in_order(&panes),
            [Some(0), Some(1), Some(2), Some(3), None, None]
        );
    }

    #[test]
    fn grow_only_covers_empty_panes() {
        let panes = filled(Preset::Four, 2);
        let first = panes.reading_order()[0];
        let allowed = [Side::Right, Side::Down].map(|side| panes.can_grow(first, side));
        assert_eq!(allowed, [false, true]);
    }

    #[test]
    fn occupied_pane_cannot_be_removed() {
        let mut panes = filled(Preset::Four, 1);
        let first = panes.reading_order()[0];
        assert_eq!(panes.remove(first), Err(LayoutError::Blocked));
    }

    #[test]
    fn taking_the_solo_content_leaves_solo() {
        let mut panes = filled(Preset::Four, 1);
        let first = panes.reading_order()[0];
        panes.toggle_solo(first);
        panes.take(first);
        assert_eq!(panes.solo(), None);
    }
}
