//! Laying a document out into pages. Names no node type: every kind of node brings its own layout.

mod cache;
mod flow;
mod fragment;
mod layout;
mod pages;
mod paint;
mod resources;
mod token;

pub use ed_base::{Au, Size};
pub use fragment::{Fragment, Grid, Kept, Payload, Placed, SheetObject, Step, Stepped};
pub use layout::{
    Appeal, Aside, AsideFn, BlockLayout, ColumnsFn, Cx, Flow, FurnishFn, Keep, LabelFn, Labels, LabelsKept,
    Layouts, LooseFn, Model, Outcome, Paged, Policy, Prepared, Rest, RoomFn, Rules, Section, SectionsFn,
    Sheet, SheetFn, Space, StandFn, Stats, Stood, ThroughFn,
};
pub use pages::{Geometry, Page, Paginator};
pub use paint::{
    Boxes, Hit, boxes_of_page, caret, caret_in, cover, frame, frame_in, grids_in, hit, line_edge, line_step,
    object, object_in, paint, paint_fragment, step, text_nodes, text_nodes_all,
};
pub use resources::{Reading, Resources, StandIn, StandInMark, StandIns};
pub use token::{Part, Token};
