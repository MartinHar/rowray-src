//! Find & replace state of one grid (step 21). The find text and its options are the grid
//! search's, so its highlights, count and next match serve the replace too.

use rowray_core::edit::ReplacePlan;

use crate::grid::bulk::PlanJob;

/// The find & replace window.
#[derive(Default)]
pub struct ReplaceState {
    /// The window is open.
    pub open: bool,
    /// The replacement as typed.
    pub with: String,
    /// Put the keyboard in the Find field on the next frame.
    pub focus: bool,
    /// Planning Replace all.
    pub job: Option<PlanJob>,
    /// A plan waiting for the user to apply it, made at this edit version.
    pub plan: Option<(ReplacePlan, u64)>,
    /// Why the last Replace all couldn't be planned.
    pub error: Option<String>,
}

impl std::fmt::Debug for ReplaceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the texts: they may be values from the file.
        f.debug_struct("ReplaceState")
            .field("open", &self.open)
            .field("planning", &self.job.is_some())
            .field("plan", &self.plan.as_ref().map(|(p, _)| p.cells.len()))
            .finish_non_exhaustive()
    }
}
