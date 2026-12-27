// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model OperatorFactory.java
/// What an operator does besides being listed with its operands.
#[derive(Debug, Clone, Copy)]
pub(super) enum Action {
    List,
    SelectDeviceColor {
        space: &'static str,
        stroke: bool,
    },
    SelectColorSpace {
        stroke: bool,
    },
    SelectColorOrPattern {
        stroke: bool,
    },
    /// Listed only where color operators are enabled.
    ListColor,
    ApplyExtGState,
    SetFont,
    SetRenderingMode,
    ShowText,
    PaintPath {
        fill: bool,
        stroke: bool,
    },
    PaintShading,
    PaintXObject,
    SaveState,
    RestoreState,
    BeginMarkedContent,
    BeginMarkedContentWithProperties,
    EndMarkedContent,
    MarkPointWithProperties,
    /// `d1`: the glyph gets its color from outside.
    DisableColorOperators,
    /// `BI` with the parameters as its last operand, listed as three operators.
    InlineImage,
}

/// The type of the object model and the action for an operator.
pub(super) fn operator_type(name: &str) -> Option<(&'static str, Action)> {
    use Action::*;
    let device = |space, stroke| SelectDeviceColor { space, stroke };
    let paint = |fill, stroke| PaintPath { fill, stroke };
    Some(match name {
        "d" => ("Op_d", List),
        "gs" => ("Op_gs", ApplyExtGState),
        "i" => ("Op_i", List),
        "J" => ("Op_J_line_cap", List),
        "j" => ("Op_j_line_join", List),
        "M" => ("Op_M_miter_limit", List),
        "ri" => ("Op_ri", ListColor),
        "w" => ("Op_w_line_width", List),

        "BMC" => ("Op_BMC", BeginMarkedContent),
        "BDC" => ("Op_BDC", BeginMarkedContentWithProperties),
        "EMC" => ("Op_EMC", EndMarkedContent),
        "MP" => ("Op_MP", List),
        "DP" => ("Op_DP", MarkPointWithProperties),

        "W" => ("Op_W_clip", List),
        "W*" => ("Op_WStar", List),

        "G" => ("Op_G_stroke", device("DeviceGray", true)),
        "g" => ("Op_g_fill", device("DeviceGray", false)),
        "RG" => ("Op_RG_stroke", device("DeviceRGB", true)),
        "rg" => ("Op_rg_fill", device("DeviceRGB", false)),
        "K" => ("Op_K_stroke", device("DeviceCMYK", true)),
        "k" => ("Op_k_fill", device("DeviceCMYK", false)),
        "CS" => ("OpColor", SelectColorSpace { stroke: true }),
        "cs" => ("OpColor", SelectColorSpace { stroke: false }),
        "SCN" => ("Op_SCN_stroke", SelectColorOrPattern { stroke: true }),
        "scn" => ("Op_scn_fill", SelectColorOrPattern { stroke: false }),
        "SC" => ("Op_SC_stroke", ListColor),
        "sc" => ("Op_sc_fill", ListColor),

        "BT" => ("Op_BT", List),
        "ET" => ("Op_ET", List),
        "Td" => ("Op_Td", List),
        "TD" => ("Op_TD_Big", List),
        "Tm" => ("Op_Tm", List),
        "T*" => ("Op_T_Star", List),
        "Tj" => ("Op_Tj", ShowText),
        "TJ" => ("Op_TJ_Big", ShowText),
        "'" => ("Op_Quote", ShowText),
        "\"" => ("Op_DoubleQuote", ShowText),
        "Tz" => ("Op_Tz", List),
        "Tr" => ("Op_Tr", SetRenderingMode),
        "Tf" => ("Op_Tf", SetFont),
        "Tc" => ("Op_Tc", List),
        "Tw" => ("Op_Tw", List),
        "TL" => ("Op_Tl", List),
        "Ts" => ("Op_Ts", List),
        "d0" => ("Op_d0", List),
        "d1" => ("Op_d1", DisableColorOperators),

        "BX" => ("Op_BX", List),
        "EX" => ("Op_EX", List),

        "c" => ("Op_c", List),
        "h" => ("Op_h", List),
        "l" => ("Op_l", List),
        "m" => ("Op_m_moveto", List),
        "re" => ("Op_re", List),
        "v" => ("Op_v", List),
        "y" => ("Op_y", List),
        "b" => ("Op_b_closepath_fill_stroke", paint(true, true)),
        "B" => ("Op_B_fill_stroke", paint(true, true)),
        "b*" => ("Op_bstar_closepath_eofill_stroke", paint(true, true)),
        "B*" => ("Op_BStar_eofill_stroke", paint(true, true)),
        "f" => ("Op_f_fill", paint(true, false)),
        "F" => ("Op_F_fill_obsolete", paint(true, false)),
        "f*" => ("Op_FStar", paint(true, false)),
        "n" => ("Op_n", paint(false, false)),
        "s" => ("Op_s_close_stroke", paint(false, true)),
        "S" => ("Op_S_stroke", paint(false, true)),

        "sh" => ("Op_sh", PaintShading),
        "cm" => ("Op_cm", List),
        "Q" => ("Op_Q_grestore", RestoreState),
        "q" => ("Op_q_gsave", SaveState),
        "Do" => ("Op_Do", PaintXObject),
        "BI" => ("Op_EI", InlineImage),
        _ => return None,
    })
}
