use std::collections::HashMap;

use blm_layout::{Axis, Layout, LayoutError, Pane, PaneId, Preset, Side};

/// 拖动的内容放到窗格的哪个位置
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Zone {
    /// 和原来的内容交换, 空窗格则直接移过去
    Center,

    /// 在这一侧切出新窗格
    Edge(Side),
}

/// 布局和每个窗格的内容
///
/// 任何操作都不会丢掉内容, 除非调用方取走
pub(crate) struct Panes<T> {
    /// 窗格的排列
    layout: Layout,

    /// 有内容的窗格, 空窗格不在里面
    contents: HashMap<PaneId, T>,

    /// 独占整个窗口的窗格
    solo: Option<PaneId>,
}

impl<T> Panes<T> {
    /// 用预设布局创建, 窗格都是空的
    pub(crate) fn new(preset: Preset) -> Self {
        Self::from_layout(Layout::preset(preset))
    }

    /// 用已有的布局创建, 窗格都是空的
    pub(crate) fn from_layout(layout: Layout) -> Self {
        Self {
            layout,
            contents: HashMap::new(),
            solo: None,
        }
    }

    /// 窗格的排列
    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 窗格的内容, 空窗格返回 `None`
    pub(crate) fn get(&self, pane: PaneId) -> Option<&T> {
        self.contents.get(&pane)
    }

    /// 可以修改的窗格内容, 程序里通过直播的标识修改, 只有测试按窗格改
    #[cfg(test)]
    pub(crate) fn get_mut(&mut self, pane: PaneId) -> Option<&mut T> {
        self.contents.get_mut(&pane)
    }

    /// 所有窗格的内容, 顺序不固定
    pub(crate) fn contents(&self) -> impl Iterator<Item = (PaneId, &T)> {
        self.contents.iter().map(|(pane, content)| (*pane, content))
    }

    /// 所有可以修改的内容, 顺序不固定
    pub(crate) fn contents_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.contents.values_mut()
    }

    /// 找到内容符合条件的窗格
    pub(crate) fn find(&self, matches: impl Fn(&T) -> bool) -> Option<PaneId> {
        self.contents
            .iter()
            .find(|(_, content)| matches(content))
            .map(|(pane, _)| *pane)
    }

    /// 是不是所有窗格都没有内容
    pub(crate) fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    /// 独占整个窗口的窗格
    pub(crate) fn solo(&self) -> Option<PaneId> {
        self.solo
    }

    /// 让窗格独占整个窗口, 已经独占时还原
    ///
    /// 空窗格不能独占
    pub(crate) fn toggle_solo(&mut self, pane: PaneId) {
        self.solo = if self.solo == Some(pane) || !self.contents.contains_key(&pane) {
            None
        } else {
            Some(pane)
        };
    }

    /// 取消独占
    pub(crate) fn leave_solo(&mut self) {
        self.solo = None;
    }

    /// 找一个可以放新内容的空窗格: 优先用 `preferred`, 没有空窗格时切分最大的一个
    ///
    /// `size` 是整个布局的宽高, 用来决定往哪边切
    ///
    /// # Errors
    ///
    /// 已满 12 个并且都有内容时返回 `Full`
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

    /// 放入内容, 返回原来的内容
    pub(crate) fn put(&mut self, pane: PaneId, content: T) -> Option<T> {
        self.contents.insert(pane, content)
    }

    /// 取走内容, 窗格变空
    pub(crate) fn take(&mut self, pane: PaneId) -> Option<T> {
        if self.solo == Some(pane) {
            self.solo = None;
        }

        self.contents.remove(&pane)
    }

    /// 在一侧切出空窗格
    pub(crate) fn split(&mut self, pane: PaneId, side: Side) -> Result<PaneId, LayoutError> {
        self.layout.split(pane, side)
    }

    /// 把 `source` 的内容放到 `target`, 原来的窗格留空或换成对方的内容
    ///
    /// # Errors
    ///
    /// 窗格不存在时返回 `UnknownPane`, 需要切分但布局已满时返回 `Full`; 失败时不做任何改变
    pub(crate) fn drop_on(
        &mut self,
        source: PaneId,
        target: PaneId,
        zone: Zone,
    ) -> Result<(), LayoutError> {
        if self.layout.rect(target).is_none() || !self.contents.contains_key(&source) {
            return Err(LayoutError::UnknownPane);
        }

        let target = match zone {
            Zone::Center => target,
            Zone::Edge(side) => self.layout.split(target, side)?,
        };
        let replaced = self.contents.remove(&target);
        if let Some(content) = self.contents.remove(&source) {
            self.contents.insert(target, content);
        }
        if let Some(content) = replaced {
            self.contents.insert(source, content);
        }

        Ok(())
    }

    /// 移动窗格右边或下边的分隔线, `delta` 是占整个布局的比例
    pub(crate) fn move_divider(
        &mut self,
        pane: PaneId,
        axis: Axis,
        delta: f32,
    ) -> Result<(), LayoutError> {
        let area = self
            .layout
            .panes()
            .iter()
            .find(|candidate| candidate.id() == pane)
            .ok_or(LayoutError::UnknownPane)?
            .area();
        let end = match axis {
            Axis::Horizontal => area.column + area.column_span,
            Axis::Vertical => area.row + area.row_span,
        };

        self.layout.move_divider(axis, usize::from(end) - 1, delta)
    }

    /// 向一侧扩大, 只占用空窗格
    pub(crate) fn grow(&mut self, pane: PaneId, side: Side) -> Result<(), LayoutError> {
        let contents = &self.contents;
        self.layout
            .grow(pane, side, |pane| !contents.contains_key(&pane))?;

        Ok(())
    }

    /// 这一侧是否都是可以占用的空窗格
    pub(crate) fn can_grow(&self, pane: PaneId, side: Side) -> bool {
        self.layout
            .can_grow(pane, side, |pane| self.is_vacant(pane))
    }

    /// 删除窗格, 由相邻窗格补上, 返回窗格里原来的内容
    ///
    /// # Errors
    ///
    /// 布局不允许删除时返回布局的错误, 这时内容留在原处
    pub(crate) fn remove(&mut self, pane: PaneId) -> Result<Option<T>, LayoutError> {
        self.layout.remove(pane)?;
        if self.solo == Some(pane) {
            self.solo = None;
        }

        Ok(self.contents.remove(&pane))
    }

    /// 布局是否允许删除这个窗格, 有没有内容都可以
    pub(crate) fn can_remove(&self, pane: PaneId) -> bool {
        self.layout.can_remove(pane)
    }

    /// 换成另一种布局, 内容按原来的顺序放入
    ///
    /// 返回放不下的内容
    pub(crate) fn apply(&mut self, layout: Layout) -> Vec<T> {
        let mut contents: Vec<_> = self
            .reading_order()
            .into_iter()
            .filter_map(|pane| self.contents.remove(&pane))
            .collect();
        self.layout = layout;
        self.solo = None;

        let vacancies = self.reading_order();
        let excess = contents.split_off(contents.len().min(vacancies.len()));
        self.contents = vacancies.into_iter().zip(contents).collect();

        excess
    }

    /// 窗格存在并且没有内容
    pub(crate) fn is_vacant(&self, pane: PaneId) -> bool {
        self.layout.rect(pane).is_some() && !self.contents.contains_key(&pane)
    }

    /// 从上到下, 从左到右的第一个空窗格
    pub(crate) fn first_vacant(&self) -> Option<PaneId> {
        self.reading_order()
            .into_iter()
            .find(|pane| self.is_vacant(*pane))
    }

    /// 从上到下, 从左到右排列窗格
    pub(crate) fn reading_order(&self) -> Vec<PaneId> {
        let mut panes: Vec<_> = self.layout.panes().iter().collect();
        panes.sort_by_key(|pane| (pane.area().row, pane.area().column));

        panes.into_iter().map(Pane::id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16:9 的窗口
    const SIZE: (f32, f32) = (1600.0, 900.0);

    /// 依次放入编号, 没有空窗格时切分
    fn filled(preset: Preset, count: u32) -> Panes<u32> {
        let mut panes = Panes::new(preset);
        for number in 0..count {
            let pane = panes.vacancy(None, SIZE).unwrap();
            assert_eq!(panes.put(pane, number), None);
        }

        panes
    }

    /// 从上到下, 从左到右的内容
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

    /// 指定的窗格已经有内容时改用其他空窗格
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

    /// 放不下的内容要交还给调用方, 不能丢掉
    #[test]
    fn smaller_preset_returns_the_excess() {
        let mut panes = filled(Preset::Six, 6);
        assert_eq!(panes.apply(Layout::preset(Preset::Four)), [4, 5]);
    }

    #[test]
    fn larger_preset_keeps_the_order() {
        let mut panes = filled(Preset::Four, 4);
        panes.apply(Layout::preset(Preset::Six));
        assert_eq!(
            in_order(&panes),
            [Some(0), Some(1), Some(2), Some(3), None, None]
        );
    }

    /// 邻格有内容时不能扩大
    #[test]
    fn grow_only_covers_empty_panes() {
        let panes = filled(Preset::Four, 2);
        let first = panes.reading_order()[0];
        let allowed = [Side::Right, Side::Down].map(|side| panes.can_grow(first, side));
        assert_eq!(allowed, [false, true]);
    }

    #[test]
    fn removing_an_occupied_pane_returns_its_content() {
        let mut panes = filled(Preset::Four, 1);
        let first = panes.reading_order()[0];
        assert_eq!(panes.remove(first), Ok(Some(0)));
    }

    #[test]
    fn removed_pane_leaves_the_layout() {
        let mut panes = filled(Preset::Four, 1);
        let first = panes.reading_order()[0];
        panes.remove(first).unwrap();
        assert_eq!(panes.layout().panes().len(), 3);
    }

    #[test]
    fn dropping_on_the_center_swaps_contents() {
        let mut panes = filled(Preset::Four, 2);
        let order = panes.reading_order();
        panes.drop_on(order[0], order[1], Zone::Center).unwrap();
        assert_eq!(in_order(&panes), [Some(1), Some(0), None, None]);
    }

    #[test]
    fn dropping_on_an_empty_pane_moves_the_content() {
        let mut panes = filled(Preset::Four, 1);
        let order = panes.reading_order();
        panes.drop_on(order[0], order[3], Zone::Center).unwrap();
        assert_eq!(in_order(&panes), [None, None, None, Some(0)]);
    }

    #[test]
    fn dropping_on_an_edge_splits_the_target() {
        let mut panes = filled(Preset::Four, 2);
        let order = panes.reading_order();
        panes
            .drop_on(order[0], order[1], Zone::Edge(Side::Left))
            .unwrap();
        assert_eq!(in_order(&panes), [None, Some(0), Some(1), None, None]);
    }

    /// 目标不存在或布局已满时, 所有内容留在原处
    #[test]
    fn failed_drop_keeps_every_content() {
        let mut panes = filled(Preset::Twelve, 12);
        let order = panes.reading_order();
        let before = in_order(&panes);
        let result = panes.drop_on(order[0], order[1], Zone::Edge(Side::Left));
        assert_eq!(result, Err(LayoutError::Full));
        assert_eq!(in_order(&panes), before);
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
