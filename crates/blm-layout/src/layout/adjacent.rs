use super::{Area, Axis, Layout, LayoutError, PaneId, Side};

/// 删除窗格时尝试由哪一侧补位, 按这个顺序
const FILL_SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Up, Side::Down];

impl Layout {
    /// 向指定侧扩大窗格, 返回被完全占用而删除的空窗格标识
    ///
    /// # Errors
    ///
    /// 找不到目标时返回 `UnknownPane`, 没有可覆盖的连续空区域时返回 `Blocked`
    pub fn grow(
        &mut self,
        pane: PaneId,
        side: Side,
        is_empty: impl Fn(PaneId) -> bool,
    ) -> Result<Vec<PaneId>, LayoutError> {
        let index = self.pane_index(pane)?;
        let plan = self.grow_plan(self.panes[index].area, side, is_empty)?;
        let axis = side.axis();
        let target = self.panes[index].area.range(axis);
        let target = if side.is_forward() {
            target.start..target.end + plan.depth
        } else {
            target.start - plan.depth..target.end
        };
        self.panes[index].area.set_range(axis, target);

        let mut removed = Vec::new();
        for neighbor in plan.neighbors {
            let pane = &mut self.panes[neighbor];
            let mut range = pane.area.range(axis);

            if range.len() == plan.depth {
                removed.push(pane.id);
            } else {
                if side.is_forward() {
                    range.start += plan.depth;
                } else {
                    range.end -= plan.depth;
                }
                pane.area.set_range(axis, range);
            }
        }

        self.panes.retain(|pane| !removed.contains(&pane.id));
        self.tidy();

        Ok(removed)
    }

    /// 判断指定窗格能否向这一侧扩大
    pub fn can_grow(&self, pane: PaneId, side: Side, is_empty: impl Fn(PaneId) -> bool) -> bool {
        self.pane(pane)
            .is_ok_and(|pane| self.has_aligned_neighbors(pane.area, side, &is_empty))
    }

    /// 删除调用方确认已清空的窗格, 由相邻窗格补齐
    ///
    /// # Errors
    ///
    /// 找不到目标时返回 `UnknownPane`, 只剩一个窗格时返回 `LastPane`, 邻居无法补齐时返回 `Blocked`
    pub fn remove(&mut self, pane: PaneId) -> Result<(), LayoutError> {
        let index = self.pane_index(pane)?;
        if self.panes.len() == 1 {
            return Err(LayoutError::LastPane);
        }

        let area = self.panes[index].area;
        let (side, neighbors) = self.fill_plan(area).ok_or(LayoutError::Blocked)?;
        let axis = side.axis();
        let gap = area.range(axis);

        for neighbor in neighbors {
            let area = &mut self.panes[neighbor].area;
            let mut range = area.range(axis);
            if side.is_forward() {
                range.start = gap.start;
            } else {
                range.end = gap.end;
            }
            area.set_range(axis, range);
        }

        self.panes.remove(index);
        self.tidy();

        Ok(())
    }

    /// 判断删除该窗格后, 相邻窗格能否补齐空缺
    #[must_use]
    pub fn can_remove(&self, pane: PaneId) -> bool {
        self.pane(pane).is_ok_and(|pane| {
            FILL_SIDES
                .into_iter()
                .any(|side| self.has_aligned_neighbors(pane.area, side, |_| true))
        })
    }

    /// 计算扩大时要占用的邻格
    ///
    /// # Errors
    ///
    /// 那一侧没有整齐的空窗格时返回 [`LayoutError::Blocked`]
    fn grow_plan(
        &self,
        area: Area,
        side: Side,
        is_empty: impl Fn(PaneId) -> bool,
    ) -> Result<GrowPlan, LayoutError> {
        let neighbors = self
            .edge_neighbors(area, side)
            .ok_or(LayoutError::Blocked)?;
        if neighbors
            .iter()
            .any(|&index| !is_empty(self.panes[index].id))
        {
            return Err(LayoutError::Blocked);
        }

        // 以最浅的邻格为界, 确保扩大后仍是矩形, 较深的邻格也只留一个矩形
        let depth = neighbors
            .iter()
            .map(|&index| self.panes[index].area.range(side.axis()).len())
            .min()
            .ok_or(LayoutError::Blocked)?;

        Ok(GrowPlan { neighbors, depth })
    }

    /// 找到删除 `area` 后由哪一侧的哪些邻格补位, 都不合适时返回 `None`
    fn fill_plan(&self, area: Area) -> Option<(Side, Vec<usize>)> {
        // 只移动最少的邻格, 数量相同时沿用草稿的左, 右, 上, 下顺序
        FILL_SIDES
            .into_iter()
            .filter_map(|side| Some((side, self.edge_neighbors(area, side)?)))
            .min_by_key(|(_, neighbors)| neighbors.len())
    }

    /// 正好铺满 `area` 一侧的邻格, 有邻格超出边缘时返回 `None`
    fn edge_neighbors(&self, area: Area, side: Side) -> Option<Vec<usize>> {
        let axis = side.axis();
        let perpendicular = axis.perpendicular();
        let target = area.range(axis);
        let edge = area.range(perpendicular);
        let mut neighbors = Vec::new();

        for (index, pane) in self.panes.iter().enumerate() {
            let range = pane.area.range(axis);
            let touches = if side.is_forward() {
                range.start == target.end
            } else {
                range.end == target.start
            };
            let span = pane.area.range(perpendicular);
            if !touches || span.end <= edge.start || edge.end <= span.start {
                continue;
            }

            // 跨过目标边缘的邻格无法整齐补位, 截断它会破坏矩形
            if span.start < edge.start || span.end > edge.end {
                return None;
            }

            neighbors.push(index);
        }

        // 布局铺满, 所以只要存在邻格且没有跨过边缘, 邻格就完整覆盖这一侧
        (!neighbors.is_empty()).then_some(neighbors)
    }

    /// 无分配地检查 `area` 某一侧是否存在整齐铺满且全部满足 `allow` 的邻格
    fn has_aligned_neighbors(
        &self,
        area: Area,
        side: Side,
        allow: impl Fn(PaneId) -> bool,
    ) -> bool {
        let axis = side.axis();
        let perpendicular = axis.perpendicular();
        let target = area.range(axis);
        let edge = area.range(perpendicular);
        let mut found = false;

        for pane in &self.panes {
            let range = pane.area.range(axis);
            let touches = if side.is_forward() {
                range.start == target.end
            } else {
                range.end == target.start
            };
            let span = pane.area.range(perpendicular);
            if !touches || span.end <= edge.start || edge.end <= span.start {
                continue;
            }

            if span.start < edge.start || span.end > edge.end || !allow(pane.id) {
                return false;
            }

            found = true;
        }

        found
    }

    /// 去掉没有窗格使用的分隔线, 把两侧的轨道合并
    fn tidy(&mut self) {
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let count = self.tracks_mut(axis).len();

            // 网格铺满时, 任何窗格的结束边缘也是另一个窗格的开始边缘; 从后往前移除无人使用的线, 前方轨道的编号不受影响
            for line in (1..count).rev() {
                if self
                    .panes
                    .iter()
                    .any(|pane| pane.area.range(axis).start == line)
                {
                    continue;
                }

                let tracks = self.tracks_mut(axis);
                let removed = tracks.remove(line);
                tracks[line - 1] += removed;

                for pane in &mut self.panes {
                    let mut range = pane.area.range(axis);
                    range.start -= usize::from(range.start > line);
                    range.end -= usize::from(range.end > line);
                    pane.area.set_range(axis, range);
                }
            }
        }
    }
}

/// 扩大窗格需要的改动
struct GrowPlan {
    /// 会被占用的邻格在 `panes` 里的位置
    neighbors: Vec<usize>,

    /// 向邻格推进的轨道数
    depth: usize,
}
