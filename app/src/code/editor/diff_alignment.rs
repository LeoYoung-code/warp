//! 并排差异布局的行对齐。
//! 基线文件与修改后的文件分别显示在两个面板中。仅存在于一侧的行在另一侧对应空白补齐行，使未修改行及成对的删除、新增行保持相同的垂直位置。

use std::ops::Range;

/// 基线与修改后文本之间的一段连续变更，行号从 0 开始。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSpan {
    /// 基线中删除或被替换的行；纯新增时为空。
    pub base: Range<usize>,
    /// 修改后文本中新增的行；纯删除时为空。
    pub modified: Range<usize>,
}

/// 对齐布局中的一行；某侧为 `None` 表示该侧显示空白补齐行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignedRow {
    pub base: Option<usize>,
    pub modified: Option<usize>,
    pub is_change: bool,
}

/// 一个面板中连续的空白补齐行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapRun {
    /// 这些补齐行插入到指定面板行之前，行号从 0 开始；文件末尾的补齐行使用该面板的总行数。
    pub insert_before: usize,
    pub count: usize,
}

/// 差异的对齐行，以及对齐行与两侧源文件行号之间的索引。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffAlignment {
    rows: Vec<AlignedRow>,
    row_by_base_line: Vec<usize>,
    row_by_modified_line: Vec<usize>,
}

impl DiffAlignment {
    /// 对齐 `base_line_count` 条基线行与 `modified_line_count` 条修改后行。
    /// `spans` 可无序传入；同一变更中的删除行与新增行依次配对，较长一侧剩余的行在另一侧对应空白补齐行。
    pub fn new(
        mut spans: Vec<ChangeSpan>,
        base_line_count: usize,
        modified_line_count: usize,
    ) -> Self {
        spans.sort_by_key(|span| (span.modified.start, span.base.start));

        let mut rows = Vec::with_capacity(base_line_count.max(modified_line_count));
        let mut base_cursor = 0;
        let mut modified_cursor = 0;

        for span in spans {
            let context = span.modified.start.saturating_sub(modified_cursor);
            push_context(&mut rows, &mut base_cursor, &mut modified_cursor, context);
            push_change(
                &mut rows,
                &mut base_cursor,
                &mut modified_cursor,
                span.base.len(),
                span.modified.len(),
            );
        }

        let remaining_base = base_line_count.saturating_sub(base_cursor);
        let remaining_modified = modified_line_count.saturating_sub(modified_cursor);
        let trailing_context = remaining_base.min(remaining_modified);
        push_context(
            &mut rows,
            &mut base_cursor,
            &mut modified_cursor,
            trailing_context,
        );
        push_change(
            &mut rows,
            &mut base_cursor,
            &mut modified_cursor,
            remaining_base - trailing_context,
            remaining_modified - trailing_context,
        );

        let mut row_by_base_line = vec![0; base_cursor];
        let mut row_by_modified_line = vec![0; modified_cursor];
        for (row_index, row) in rows.iter().enumerate() {
            if let Some(line) = row.base {
                row_by_base_line[line] = row_index;
            }
            if let Some(line) = row.modified {
                row_by_modified_line[line] = row_index;
            }
        }

        Self {
            rows,
            row_by_base_line,
            row_by_modified_line,
        }
    }

    pub fn rows(&self) -> &[AlignedRow] {
        &self.rows
    }

    /// 需要插入基线侧（左侧）的空白补齐行。
    pub fn base_gaps(&self) -> Vec<GapRun> {
        self.gaps(|row| row.base)
    }

    /// 需要插入修改侧（右侧）的空白补齐行。
    pub fn modified_gaps(&self) -> Vec<GapRun> {
        self.gaps(|row| row.modified)
    }

    /// 软换行时两侧的补齐行，返回 `(base, modified)`。
    /// `base_rows` 和 `modified_rows` 表示各源文件行换行后的显示行数，缺失项按 1 行处理。每个对齐行取两侧较大的高度：较短一侧在该行后补空白行；原本为空的一侧补足对侧的显示行数。所有源文件行均只占一行时，结果与 [`Self::base_gaps`]、[`Self::modified_gaps`] 一致。
    pub fn wrapped_gaps(
        &self,
        base_rows: &[usize],
        modified_rows: &[usize],
    ) -> (Vec<GapRun>, Vec<GapRun>) {
        let rows_of = |rows: &[usize], line: Option<usize>| {
            line.map(|line| rows.get(line).copied().unwrap_or(1).max(1))
        };
        let mut base_gaps = Vec::new();
        let mut modified_gaps = Vec::new();
        let mut next_base_line = 0;
        let mut next_modified_line = 0;
        for row in &self.rows {
            let base = rows_of(base_rows, row.base);
            let modified = rows_of(modified_rows, row.modified);
            let height = base.unwrap_or(0).max(modified.unwrap_or(0)).max(1);
            pad_side(&mut base_gaps, &mut next_base_line, row.base, base, height);
            pad_side(
                &mut modified_gaps,
                &mut next_modified_line,
                row.modified,
                modified,
                height,
            );
        }
        (base_gaps, modified_gaps)
    }

    /// 基线中删除或被替换的行范围，相邻范围会合并。
    pub fn changed_base_lines(&self) -> Vec<Range<usize>> {
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for row in &self.rows {
            let (true, Some(line)) = (row.is_change, row.base) else {
                continue;
            };
            match ranges.last_mut() {
                Some(range) if range.end == line => range.end = line + 1,
                _ => ranges.push(line..line + 1),
            }
        }
        ranges
    }

    /// 对齐行覆盖的基线行数。
    pub fn base_line_count(&self) -> usize {
        self.row_by_base_line.len()
    }

    /// 对齐行覆盖的修改后行数。
    pub fn modified_line_count(&self) -> usize {
        self.row_by_modified_line.len()
    }

    pub fn row_for_base_line(&self, line: usize) -> Option<usize> {
        self.row_by_base_line.get(line).copied()
    }

    pub fn row_for_modified_line(&self, line: usize) -> Option<usize> {
        self.row_by_modified_line.get(line).copied()
    }

    /// 与指定基线行位于同一个对齐行的修改后行；该侧为空时返回 `None`。
    pub fn modified_line_for_base_line(&self, line: usize) -> Option<usize> {
        self.rows.get(self.row_for_base_line(line)?)?.modified
    }

    /// 与指定修改后行位于同一个对齐行的基线行；该侧为空时返回 `None`。
    pub fn base_line_for_modified_line(&self, line: usize) -> Option<usize> {
        self.rows.get(self.row_for_modified_line(line)?)?.base
    }

    fn gaps(&self, side: impl Fn(&AlignedRow) -> Option<usize>) -> Vec<GapRun> {
        let mut gaps: Vec<GapRun> = Vec::new();
        let mut next_line = 0;
        for row in &self.rows {
            match side(row) {
                Some(line) => next_line = line + 1,
                None => match gaps.last_mut() {
                    Some(gap) if gap.insert_before == next_line => gap.count += 1,
                    _ => gaps.push(GapRun {
                        insert_before: next_line,
                        count: 1,
                    }),
                },
            }
        }
        gaps
    }
}

/// 将一个对齐行中的某一侧补足至 `height` 条显示行。
fn pad_side(
    gaps: &mut Vec<GapRun>,
    next_line: &mut usize,
    line: Option<usize>,
    rows: Option<usize>,
    height: usize,
) {
    if let Some(line) = line {
        *next_line = line + 1;
    }
    let count = height - rows.unwrap_or(0);
    if count == 0 {
        return;
    }
    match gaps.last_mut() {
        Some(gap) if gap.insert_before == *next_line => gap.count += count,
        _ => gaps.push(GapRun {
            insert_before: *next_line,
            count,
        }),
    }
}

fn push_context(
    rows: &mut Vec<AlignedRow>,
    base_cursor: &mut usize,
    modified_cursor: &mut usize,
    count: usize,
) {
    for _ in 0..count {
        rows.push(AlignedRow {
            base: Some(*base_cursor),
            modified: Some(*modified_cursor),
            is_change: false,
        });
        *base_cursor += 1;
        *modified_cursor += 1;
    }
}

fn push_change(
    rows: &mut Vec<AlignedRow>,
    base_cursor: &mut usize,
    modified_cursor: &mut usize,
    removed: usize,
    added: usize,
) {
    for offset in 0..removed.max(added) {
        let base = (offset < removed).then(|| *base_cursor + offset);
        let modified = (offset < added).then(|| *modified_cursor + offset);
        rows.push(AlignedRow {
            base,
            modified,
            is_change: true,
        });
    }
    *base_cursor += removed;
    *modified_cursor += added;
}

#[cfg(test)]
#[path = "diff_alignment_tests.rs"]
mod tests;
