//! Endgame Gear XM2 8k (wired). The official XM2 8k Configuration Tool v1.12 (firmware 1.24) is
//! the OP1 8k tool with another product ID, so protocol and layout are the OP1 8k ones.

use crate::model::*;
use crate::models::op1_8k;

pub static MODEL: Model = Model {
    key: "xm2-8k",
    name: "Endgame Gear XM2 8k",
    tested_firmware: &[],
    interfaces: &[Interface { product_id: 0x1966, link: Link::Wired }],
    protocol: op1_8k::PROTOCOL,
    layout: op1_8k::LAYOUT,
};
