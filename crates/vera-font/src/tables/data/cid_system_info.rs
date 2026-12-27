// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CharacterCollections.java
// Generated from the classes of veraPDF-parser v1.30.4.

use crate::tables::CidSystemInfo;

#[rustfmt::skip]
const ADOBE_CNS1_0: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "CNS1", supplement: 0 };

#[rustfmt::skip]
const ADOBE_CNS1_3: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "CNS1", supplement: 3 };

#[rustfmt::skip]
const ADOBE_CNS1_4: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "CNS1", supplement: 4 };

#[rustfmt::skip]
const ADOBE_CNS1_7: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "CNS1", supplement: 7 };

#[rustfmt::skip]
const ADOBE_GB1_0: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "GB1", supplement: 0 };

#[rustfmt::skip]
const ADOBE_GB1_2: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "GB1", supplement: 2 };

#[rustfmt::skip]
const ADOBE_GB1_4: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "GB1", supplement: 4 };

#[rustfmt::skip]
const ADOBE_GB1_5: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "GB1", supplement: 5 };

#[rustfmt::skip]
const ADOBE_IDENTITY_0: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Identity", supplement: 0 };

#[rustfmt::skip]
const ADOBE_JAPAN1_1: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Japan1", supplement: 1 };

#[rustfmt::skip]
const ADOBE_JAPAN1_2: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Japan1", supplement: 2 };

#[rustfmt::skip]
const ADOBE_JAPAN1_4: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Japan1", supplement: 4 };

#[rustfmt::skip]
const ADOBE_JAPAN1_5: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Japan1", supplement: 5 };

#[rustfmt::skip]
const ADOBE_JAPAN1_7: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Japan1", supplement: 7 };

#[rustfmt::skip]
const ADOBE_KOREA1_0: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Korea1", supplement: 0 };

#[rustfmt::skip]
const ADOBE_KOREA1_1: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Korea1", supplement: 1 };

#[rustfmt::skip]
const ADOBE_KOREA1_2: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "Korea1", supplement: 2 };

#[rustfmt::skip]
const ADOBE_KR_9: CidSystemInfo = CidSystemInfo { registry: "Adobe", ordering: "KR", supplement: 9 };

#[rustfmt::skip]
pub static CHARACTER_COLLECTIONS: &[(&str, [Option<CidSystemInfo>; 3])] = &[
    ("83pv-RKSJ-H", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("90ms-RKSJ-H", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("90ms-RKSJ-V", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("90msp-RKSJ-H", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("90msp-RKSJ-V", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("90pv-RKSJ-H", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("Add-RKSJ-H", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("Add-RKSJ-V", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("B5pc-H", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("B5pc-V", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("CNS-EUC-H", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("CNS-EUC-V", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("ETen-B5-H", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("ETen-B5-V", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("ETenms-B5-H", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("ETenms-B5-V", [Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_0), Some(ADOBE_CNS1_7)]),
    ("EUC-H", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("EUC-V", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("Ext-RKSJ-H", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("Ext-RKSJ-V", [Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_2), Some(ADOBE_JAPAN1_7)]),
    ("GB-EUC-H", [Some(ADOBE_GB1_0), Some(ADOBE_GB1_0), Some(ADOBE_GB1_5)]),
    ("GB-EUC-V", [Some(ADOBE_GB1_0), Some(ADOBE_GB1_0), Some(ADOBE_GB1_5)]),
    ("GBK-EUC-H", [Some(ADOBE_GB1_2), Some(ADOBE_GB1_2), Some(ADOBE_GB1_5)]),
    ("GBK-EUC-V", [Some(ADOBE_GB1_2), Some(ADOBE_GB1_2), Some(ADOBE_GB1_5)]),
    ("GBK2K-H", [Some(ADOBE_GB1_4), Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("GBK2K-V", [Some(ADOBE_GB1_4), Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("GBKp-EUC-H", [Some(ADOBE_GB1_2), Some(ADOBE_GB1_2), Some(ADOBE_GB1_5)]),
    ("GBKp-EUC-V", [Some(ADOBE_GB1_2), Some(ADOBE_GB1_2), Some(ADOBE_GB1_5)]),
    ("GBpc-EUC-H", [Some(ADOBE_GB1_0), Some(ADOBE_GB1_0), Some(ADOBE_GB1_5)]),
    ("GBpc-EUC-V", [Some(ADOBE_GB1_0), Some(ADOBE_GB1_0), Some(ADOBE_GB1_5)]),
    ("H", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
    ("HKscs-B5-H", [Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_7)]),
    ("HKscs-B5-V", [Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_7)]),
    ("Identity-H", [Some(ADOBE_IDENTITY_0), Some(ADOBE_IDENTITY_0), Some(ADOBE_IDENTITY_0)]),
    ("Identity-V", [Some(ADOBE_IDENTITY_0), Some(ADOBE_IDENTITY_0), Some(ADOBE_IDENTITY_0)]),
    ("KSC-EUC-H", [Some(ADOBE_KOREA1_0), Some(ADOBE_KOREA1_0), Some(ADOBE_KR_9)]),
    ("KSC-EUC-V", [Some(ADOBE_KOREA1_0), Some(ADOBE_KOREA1_0), Some(ADOBE_KR_9)]),
    ("KSCms-UHC-H", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("KSCms-UHC-HW-H", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("KSCms-UHC-HW-V", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("KSCms-UHC-V", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("KSCpc-EUC-H", [Some(ADOBE_KOREA1_0), Some(ADOBE_KOREA1_0), Some(ADOBE_KR_9)]),
    ("UniCNS-UCS2-H", [Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_7)]),
    ("UniCNS-UCS2-V", [Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_3), Some(ADOBE_CNS1_7)]),
    ("UniCNS-UTF16-H", [None, Some(ADOBE_CNS1_4), Some(ADOBE_CNS1_7)]),
    ("UniCNS-UTF16-V", [None, Some(ADOBE_CNS1_4), Some(ADOBE_CNS1_7)]),
    ("UniGB-UCS2-H", [Some(ADOBE_GB1_4), Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("UniGB-UCS2-V", [Some(ADOBE_GB1_4), Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("UniGB-UTF16-H", [None, Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("UniGB-UTF16-V", [None, Some(ADOBE_GB1_4), Some(ADOBE_GB1_5)]),
    ("UniJIS-UCS2-H", [Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_7)]),
    ("UniJIS-UCS2-HW-H", [Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_7)]),
    ("UniJIS-UCS2-HW-V", [Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_7)]),
    ("UniJIS-UCS2-V", [Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_4), Some(ADOBE_JAPAN1_7)]),
    ("UniJIS-UTF16-H", [None, Some(ADOBE_JAPAN1_5), Some(ADOBE_JAPAN1_7)]),
    ("UniJIS-UTF16-V", [None, Some(ADOBE_JAPAN1_5), Some(ADOBE_JAPAN1_7)]),
    ("UniKS-UCS2-H", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("UniKS-UCS2-V", [Some(ADOBE_KOREA1_1), Some(ADOBE_KOREA1_1), Some(ADOBE_KR_9)]),
    ("UniKS-UTF16-H", [None, Some(ADOBE_KOREA1_2), Some(ADOBE_KR_9)]),
    ("UniKS-UTF16-V", [None, Some(ADOBE_KOREA1_2), Some(ADOBE_KR_9)]),
    ("V", [Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_1), Some(ADOBE_JAPAN1_7)]),
];
