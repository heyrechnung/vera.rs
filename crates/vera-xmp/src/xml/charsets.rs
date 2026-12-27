// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Character encodings the XML parser of the reference container (JDK 11 without the module
//! jdk.charsets) accepts in an XML declaration, apart from the Unicode ones. Names are lower case
//! and compared without regard to case.

/// US-ASCII: a byte above 0x7F is an error.
pub(super) const ASCII: &[&str] = &[
    "ansi_x3.4-1968",
    "ansi_x3.4-1986",
    "ascii",
    "ibm367",
    "iso646-us",
    "us-ascii",
    "cp367",
    "csascii",
    "iso-ir-6",
    "us",
];

pub(super) const LATIN1: &[&str] = &[
    "ibm-819",
    "ibm819",
    "iso-8859-1",
    "iso8859-1",
    "iso8859_1",
    "iso_8859-1",
    "iso_8859_1",
    "cp819",
    "csisolatin1",
    "iso-ir-100",
    "l1",
    "latin1",
];

/// Encodings the JDK reads and this crate does not.
pub(super) const UNSUPPORTED: &[&str] = &[
    "ascii7",
    "big5",
    "big5-hkscs",
    "big5_hkscs",
    "big5_solaris",
    "big5hk",
    "big5hkscs",
    "cesu-8",
    "cesu8",
    "cns11643",
    "cp737",
    "cp775",
    "cp855",
    "cp857",
    "cp862",
    "cp866",
    "cp874",
    "cp936",
    "csbig5",
    "cscesu-8",
    "cseuckr",
    "cseucpkdfmtjapanese",
    "cshalfwidthkatakana",
    "csibm857",
    "csibm862",
    "csibm866",
    "cspc862latinhebrew",
    "cspcp855",
    "csshiftjis",
    "cswindows31j",
    "euc-cn",
    "euc-jp",
    "euc-jp-linux",
    "euc-kr",
    "euc-tw",
    "euc_cn",
    "euc_jp",
    "euc_jp_linux",
    "euc_jp_solaris",
    "euc_kr",
    "euc_tw",
    "euccn",
    "eucjis",
    "eucjp",
    "eucjp-open",
    "euckr",
    "euctw",
    "extended_unix_code_packed_format_for_japanese",
    "gb18030",
    "gb18030-2022",
    "gb2312",
    "gb2312-1980",
    "gb2312-80",
    "gbk",
    "ibm-737",
    "ibm-775",
    "ibm-855",
    "ibm-857",
    "ibm-862",
    "ibm-866",
    "ibm-874",
    "ibm737",
    "ibm775",
    "ibm855",
    "ibm857",
    "ibm862",
    "ibm866",
    "ibm874",
    "jis0201",
    "jis_x0201",
    "johab",
    "ks_c_5601-1987",
    "ksc5601",
    "ksc5601-1987",
    "ksc5601-1992",
    "ksc5601_1987",
    "ksc5601_1992",
    "ksc_5601",
    "ms1361",
    "ms932",
    "ms936",
    "ms_kanji",
    "pck",
    "shift-jis",
    "shift_jis",
    "sjis",
    "tis-620",
    "tis620",
    "tis620.2533",
    "windows-31j",
    "windows-932",
    "windows-936",
    "x-big5-solaris",
    "x-euc-cn",
    "x-euc-jp",
    "x-euc-jp-linux",
    "x-euc-tw",
    "x-eucjp",
    "x-eucjp-open",
    "x-ibm737",
    "x-ibm874",
    "x-johab",
    "x-pck",
    "x-sjis",
    "x0201",
];

/// The names that work in an XML 1.1 document, where the JDK does not know the others.
pub(super) const XML_1_1_NAMES: &[&str] = &[
    "ansi_x3.4-1968",
    "ansi_x3.4-1986",
    "arabic",
    "ascii",
    "asmo-708",
    "big5",
    "ccsid00858",
    "cp00858",
    "cp367",
    "cp437",
    "cp775",
    "cp819",
    "cp850",
    "cp852",
    "cp855",
    "cp857",
    "cp862",
    "cp866",
    "cp936",
    "csascii",
    "csbig5",
    "cseuckr",
    "cseucpkdfmtjapanese",
    "csibm857",
    "csibm866",
    "csisolatin1",
    "csisolatin2",
    "csisolatin3",
    "csisolatin4",
    "csisolatin5",
    "csisolatinarabic",
    "csisolatincyrillic",
    "csisolatingreek",
    "csisolatinhebrew",
    "cskoi8r",
    "cspc850multilingual",
    "cspc862latinhebrew",
    "cspc8codepage437",
    "cspcp852",
    "csshiftjis",
    "cswindows31j",
    "cyrillic",
    "ecma-114",
    "ecma-118",
    "elot_928",
    "euc-jp",
    "euc-kr",
    "extended_unix_code_packed_format_for_japanese",
    "gb18030",
    "gb2312",
    "gbk",
    "greek",
    "greek8",
    "hebrew",
    "ibm-437",
    "ibm-775",
    "ibm-819",
    "ibm-850",
    "ibm-852",
    "ibm-855",
    "ibm-857",
    "ibm-858",
    "ibm-862",
    "ibm-866",
    "ibm00858",
    "ibm367",
    "ibm437",
    "ibm775",
    "ibm819",
    "ibm850",
    "ibm852",
    "ibm855",
    "ibm857",
    "ibm862",
    "ibm866",
    "iso-8859-1",
    "iso-8859-13",
    "iso-8859-15",
    "iso-8859-2",
    "iso-8859-3",
    "iso-8859-4",
    "iso-8859-5",
    "iso-8859-6",
    "iso-8859-7",
    "iso-8859-8",
    "iso-8859-9",
    "iso-ir-100",
    "iso-ir-101",
    "iso-ir-109",
    "iso-ir-110",
    "iso-ir-126",
    "iso-ir-127",
    "iso-ir-138",
    "iso-ir-144",
    "iso-ir-148",
    "iso-ir-6",
    "iso646-us",
    "iso_8859-1",
    "iso_8859-15",
    "iso_8859-2",
    "iso_8859-3",
    "iso_8859-4",
    "iso_8859-5",
    "iso_8859-6",
    "iso_8859-7",
    "iso_8859-8",
    "iso_8859-9",
    "koi8-r",
    "ks_c_5601-1987",
    "ksc_5601",
    "l1",
    "l2",
    "l3",
    "l4",
    "l5",
    "latin-9",
    "latin1",
    "latin2",
    "latin3",
    "latin4",
    "latin5",
    "ms936",
    "ms_kanji",
    "shift_jis",
    "tis-620",
    "us",
    "us-ascii",
    "utf-8",
    "windows-1250",
    "windows-1251",
    "windows-1252",
    "windows-1253",
    "windows-1254",
    "windows-1257",
    "windows-31j",
    "windows-936",
    "x0201",
];

pub(super) struct SingleByte {
    pub names: &'static [&'static str],
    /// The characters for the bytes 0x80 to 0xFF.
    pub upper_half: &'static str,
}

pub(super) const SINGLE_BYTE: &[SingleByte] = &[
    // US-ASCII under a name of Java, which replaces the other bytes instead of failing
    SingleByte {
        names: &["default"],
        upper_half: "\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}",
    },
    SingleByte {
        names: &[
            "asmo-708",
            "ecma-114",
            "iso-8859-6",
            "iso8859-6",
            "iso_8859-6",
            "arabic",
            "cp1089",
            "csisolatinarabic",
            "ibm-1089",
            "ibm1089",
            "iso-ir-127",
            "iso8859_6",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}\u{fffd}\u{fffd}\u{fffd}¤\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{60c}\u{ad}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{61b}\u{fffd}\u{fffd}\u{fffd}\u{61f}\
            \u{fffd}\u{621}\u{622}\u{623}\u{624}\u{625}\u{626}\u{627}\u{628}\u{629}\u{62a}\u{62b}\u{62c}\u{62d}\u{62e}\u{62f}\
            \u{630}\u{631}\u{632}\u{633}\u{634}\u{635}\u{636}\u{637}\u{638}\u{639}\u{63a}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{640}\u{641}\u{642}\u{643}\u{644}\u{645}\u{646}\u{647}\u{648}\u{649}\u{64a}\u{64b}\u{64c}\u{64d}\u{64e}\u{64f}\
            \u{650}\u{651}\u{652}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}",
    },
    SingleByte {
        names: &["cp1252", "windows-1252", "cp5348", "ibm-1252", "ibm1252"],
        upper_half: "\
            €\u{fffd}‚ƒ„…†‡ˆ‰Š‹Œ\u{fffd}Ž\u{fffd}\
            \u{fffd}‘’“”•–—˜™š›œ\u{fffd}žŸ\
            \u{a0}¡¢£¤¥¦§¨©ª«¬\u{ad}®¯\
            °±²³´µ¶·¸¹º»¼½¾¿\
            ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ\
            ÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß\
            àáâãäåæçèéêëìíîï\
            ðñòóôõö÷øùúûüýþÿ",
    },
    SingleByte {
        names: &[
            "ecma-118",
            "elot_928",
            "iso-8859-7",
            "iso_8859-7",
            "cp813",
            "csisolatingreek",
            "greek",
            "greek8",
            "ibm-813",
            "ibm813",
            "iso-ir-126",
            "iso8859-7",
            "iso8859_7",
            "sun_eu_greek",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}‘’£€₯¦§¨©ͺ«¬\u{ad}\u{fffd}―\
            °±²³΄΅Ά·ΈΉΊ»Ό½ΎΏ\
            ΐΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟ\
            ΠΡ\u{fffd}ΣΤΥΦΧΨΩΪΫάέήί\
            ΰαβγδεζηθικλμνξο\
            πρςστυφχψωϊϋόύώ\u{fffd}",
    },
    SingleByte {
        names: &[
            "ibm-923",
            "ibm923",
            "iso-8859-15",
            "iso8859-15",
            "iso8859_15",
            "iso8859_15_fdis",
            "iso_8859-15",
            "l9",
            "latin0",
            "latin9",
            "latin-9",
            "cp923",
            "csiso885915",
            "csisolatin0",
            "csisolatin9",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}¡¢£€¥Š§š©ª«¬\u{ad}®¯\
            °±²³Žµ¶·ž¹º»ŒœŸ¿\
            ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ\
            ÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß\
            àáâãäåæçèéêëìíîï\
            ðñòóôõö÷øùúûüýþÿ",
    },
    SingleByte {
        names: &[
            "ibm00858",
            "ccsid00858",
            "cp00858",
            "cp858",
            "ibm-858",
            "ibm858",
        ],
        upper_half: "\
            ÇüéâäàåçêëèïîìÄÅ\
            ÉæÆôöòûùÿÖÜø£Ø×ƒ\
            áíóúñÑªº¿®¬½¼¡«»\
            ░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐\
            └┴┬├─┼ãÃ╚╔╩╦╠═╬¤\
            ðÐÊËÈ€ÍÎÏ┘┌█▄¦Ì▀\
            ÓßÔÒõÕµþÞÚÛÙýÝ¯´\
            \u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}",
    },
    SingleByte {
        names: &[
            "ibm437",
            "cp437",
            "cspc8codepage437",
            "ibm-437",
            "windows-437",
        ],
        upper_half: "\
            ÇüéâäàåçêëèïîìÄÅ\
            ÉæÆôöòûùÿÖÜ¢£¥₧ƒ\
            áíóúñÑªº¿⌐¬½¼¡«»\
            ░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
            └┴┬├─┼╞╟╚╔╩╦╠═╬╧\
            ╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀\
            αßΓπΣσµτΦΘΩδ∞φε∩\
            ≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}",
    },
    SingleByte {
        names: &["ibm850", "cp850", "cspc850multilingual", "ibm-850"],
        upper_half: "\
            ÇüéâäàåçêëèïîìÄÅ\
            ÉæÆôöòûùÿÖÜø£Ø×ƒ\
            áíóúñÑªº¿®¬½¼¡«»\
            ░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐\
            └┴┬├─┼ãÃ╚╔╩╦╠═╬¤\
            ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀\
            ÓßÔÒõÕµþÞÚÛÙýÝ¯´\
            \u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}",
    },
    SingleByte {
        names: &["ibm852", "cp852", "cspcp852", "ibm-852"],
        upper_half: "\
            ÇüéâäůćçłëŐőîŹÄĆ\
            ÉĹĺôöĽľŚśÖÜŤťŁ×č\
            áíóúĄąŽžĘę¬źČş«»\
            ░▒▓│┤ÁÂĚŞ╣║╗╝Żż┐\
            └┴┬├─┼Ăă╚╔╩╦╠═╬¤\
            đĐĎËďŇÍÎě┘┌█▄ŢŮ▀\
            ÓßÔŃńňŠšŔÚŕŰýÝţ´\
            \u{ad}˝˛ˇ˘§÷¸°¨˙űŘř■\u{a0}",
    },
    SingleByte {
        names: &["iso-8859-11", "iso8859_11", "x-iso-8859-11"],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}กขฃคฅฆงจฉชซฌญฎฏ\
            ฐฑฒณดตถทธนบปผฝพฟ\
            ภมยรฤลฦวศษสหฬอฮฯ\
            ะัาำิีึืฺุู\u{fffd}\u{fffd}\u{fffd}\u{fffd}฿\
            เแโใไๅๆ็่้๊๋์ํ๎๏\
            ๐๑๒๓๔๕๖๗๘๙๚๛\u{fffd}\u{fffd}\u{fffd}\u{fffd}",
    },
    SingleByte {
        names: &["iso-8859-13", "iso8859-13", "iso8859_13", "iso_8859-13"],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}”¢£¤„¦§Ø©Ŗ«¬\u{ad}®Æ\
            °±²³“µ¶·ø¹ŗ»¼½¾æ\
            ĄĮĀĆÄÅĘĒČÉŹĖĢĶĪĻ\
            ŠŃŅÓŌÕÖ×ŲŁŚŪÜŻŽß\
            ąįāćäåęēčéźėģķīļ\
            šńņóōõö÷ųłśūüżž’",
    },
    SingleByte {
        names: &[
            "iso-8859-16",
            "iso8859_16",
            "iso_8859-16",
            "csiso885916",
            "iso-ir-226",
            "l10",
            "latin10",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}ĄąŁ€„Š§š©Ș«Ź\u{ad}źŻ\
            °±ČłŽ”¶·žčș»ŒœŸż\
            ÀÁÂĂÄĆÆÇÈÉÊËÌÍÎÏ\
            ĐŃÒÓÔŐÖŚŰÙÚÛÜĘȚß\
            àáâăäćæçèéêëìíîï\
            đńòóôőöśűùúûüęțÿ",
    },
    SingleByte {
        names: &[
            "iso-8859-2",
            "iso8859-2",
            "iso_8859-2",
            "cp912",
            "csisolatin2",
            "ibm-912",
            "ibm912",
            "iso-ir-101",
            "iso8859_2",
            "l2",
            "latin2",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}Ą˘Ł¤ĽŚ§¨ŠŞŤŹ\u{ad}ŽŻ\
            °ą˛ł´ľśˇ¸šşťź˝žż\
            ŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎ\
            ĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢß\
            ŕáâăäĺćçčéęëěíîď\
            đńňóôőö÷řůúűüýţ˙",
    },
    SingleByte {
        names: &[
            "iso-8859-3",
            "iso8859-3",
            "iso_8859-3",
            "cp913",
            "csisolatin3",
            "ibm-913",
            "ibm913",
            "iso-ir-109",
            "iso8859_3",
            "l3",
            "latin3",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}Ħ˘£¤\u{fffd}Ĥ§¨İŞĞĴ\u{ad}\u{fffd}Ż\
            °ħ²³´µĥ·¸ışğĵ½\u{fffd}ż\
            ÀÁÂ\u{fffd}ÄĊĈÇÈÉÊËÌÍÎÏ\
            \u{fffd}ÑÒÓÔĠÖ×ĜÙÚÛÜŬŜß\
            àáâ\u{fffd}äċĉçèéêëìíîï\
            \u{fffd}ñòóôġö÷ĝùúûüŭŝ˙",
    },
    SingleByte {
        names: &[
            "iso-8859-4",
            "iso_8859-4",
            "cp914",
            "csisolatin4",
            "ibm-914",
            "ibm914",
            "iso-ir-110",
            "iso8859-4",
            "iso8859_4",
            "l4",
            "latin4",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}ĄĸŖ¤ĨĻ§¨ŠĒĢŦ\u{ad}Ž¯\
            °ą˛ŗ´ĩļˇ¸šēģŧŊžŋ\
            ĀÁÂÃÄÅÆĮČÉĘËĖÍÎĪ\
            ĐŅŌĶÔÕÖ×ØŲÚÛÜŨŪß\
            āáâãäåæįčéęëėíîī\
            đņōķôõö÷øųúûüũū˙",
    },
    SingleByte {
        names: &[
            "iso-8859-5",
            "iso8859-5",
            "iso_8859-5",
            "cp915",
            "csisolatincyrillic",
            "cyrillic",
            "ibm-915",
            "ibm915",
            "iso-ir-144",
            "iso8859_5",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}ЁЂЃЄЅІЇЈЉЊЋЌ\u{ad}ЎЏ\
            АБВГДЕЖЗИЙКЛМНОП\
            РСТУФХЦЧШЩЪЫЬЭЮЯ\
            абвгдежзийклмноп\
            рстуфхцчшщъыьэюя\
            №ёђѓєѕіїјљњћќ§ўџ",
    },
    SingleByte {
        names: &[
            "iso-8859-8",
            "iso8859-8",
            "iso_8859-8",
            "cp916",
            "csisolatinhebrew",
            "hebrew",
            "ibm-916",
            "ibm916",
            "iso-ir-138",
            "iso8859_8",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}\u{fffd}¢£¤¥¦§¨©×«¬\u{ad}®¯\
            °±²³´µ¶·¸¹÷»¼½¾\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}‗\
            \u{5d0}\u{5d1}\u{5d2}\u{5d3}\u{5d4}\u{5d5}\u{5d6}\u{5d7}\u{5d8}\u{5d9}\u{5da}\u{5db}\u{5dc}\u{5dd}\u{5de}\u{5df}\
            \u{5e0}\u{5e1}\u{5e2}\u{5e3}\u{5e4}\u{5e5}\u{5e6}\u{5e7}\u{5e8}\u{5e9}\u{5ea}\u{fffd}\u{fffd}\u{200e}\u{200f}\u{fffd}",
    },
    SingleByte {
        names: &[
            "iso-8859-9",
            "iso8859-9",
            "iso_8859-9",
            "cp920",
            "csisolatin5",
            "ibm-920",
            "ibm920",
            "iso-ir-148",
            "iso8859_9",
            "l5",
            "latin5",
        ],
        upper_half: "\
            \u{80}\u{81}\u{82}\u{83}\u{84}\u{85}\u{86}\u{87}\u{88}\u{89}\u{8a}\u{8b}\u{8c}\u{8d}\u{8e}\u{8f}\
            \u{90}\u{91}\u{92}\u{93}\u{94}\u{95}\u{96}\u{97}\u{98}\u{99}\u{9a}\u{9b}\u{9c}\u{9d}\u{9e}\u{9f}\
            \u{a0}¡¢£¤¥¦§¨©ª«¬\u{ad}®¯\
            °±²³´µ¶·¸¹º»¼½¾¿\
            ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ\
            ĞÑÒÓÔÕÖ×ØÙÚÛÜİŞß\
            àáâãäåæçèéêëìíîï\
            ğñòóôõö÷øùúûüışÿ",
    },
    SingleByte {
        names: &["koi8-r", "cskoi8r", "koi8", "koi8_r"],
        upper_half: "\
            ─│┌┐└┘├┤┬┴┼▀▄█▌▐\
            ░▒▓⌠■∙√≈≤≥\u{a0}⌡°²·÷\
            ═║╒ё╓╔╕╖╗╘╙╚╛╜╝╞\
            ╟╠╡Ё╢╣╤╥╦╧╨╩╪╫╬©\
            юабцдефгхийклмно\
            пярстужвьызшэщчъ\
            ЮАБЦДЕФГХИЙКЛМНО\
            ПЯРСТУЖВЬЫЗШЭЩЧЪ",
    },
    SingleByte {
        names: &["koi8-u", "koi8_u"],
        upper_half: "\
            ─│┌┐└┘├┤┬┴┼▀▄█▌▐\
            ░▒▓⌠■∙√≈≤≥\u{a0}⌡°²·÷\
            ═║╒ёє╔ії╗╘╙╚╛ґ╝╞\
            ╟╠╡ЁЄ╣ІЇ╦╧╨╩╪Ґ╬©\
            юабцдефгхийклмно\
            пярстужвьызшэщчъ\
            ЮАБЦДЕФГХИЙКЛМНО\
            ПЯРСТУЖВЬЫЗШЭЩЧЪ",
    },
    SingleByte {
        names: &["ansi-1251", "cp1251", "cp5347", "windows-1251"],
        upper_half: "\
            ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏ\
            ђ‘’“”•–—\u{fffd}™љ›њќћџ\
            \u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї\
            °±Ііґµ¶·ё№є»јЅѕї\
            АБВГДЕЖЗИЙКЛМНОП\
            РСТУФХЦЧШЩЪЫЬЭЮЯ\
            абвгдежзийклмноп\
            рстуфхцчшщъыьэюя",
    },
    SingleByte {
        names: &["cp1250", "cp5346", "windows-1250"],
        upper_half: "\
            €\u{fffd}‚\u{fffd}„…†‡\u{fffd}‰Š‹ŚŤŽŹ\
            \u{fffd}‘’“”•–—\u{fffd}™š›śťžź\
            \u{a0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{ad}®Ż\
            °±˛ł´µ¶·¸ąş»Ľ˝ľż\
            ŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎ\
            ĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢß\
            ŕáâăäĺćçčéęëěíîď\
            đńňóôőö÷řůúűüýţ˙",
    },
    SingleByte {
        names: &["cp1253", "cp5349", "windows-1253"],
        upper_half: "\
            €\u{fffd}‚ƒ„…†‡\u{fffd}‰\u{fffd}‹\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}‘’“”•–—\u{fffd}™\u{fffd}›\u{fffd}\u{fffd}\u{fffd}\u{fffd}\
            \u{a0}΅Ά£¤¥¦§¨©\u{fffd}«¬\u{ad}®―\
            °±²³΄µ¶·ΈΉΊ»Ό½ΎΏ\
            ΐΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟ\
            ΠΡ\u{fffd}ΣΤΥΦΧΨΩΪΫάέήί\
            ΰαβγδεζηθικλμνξο\
            πρςστυφχψωϊϋόύώ\u{fffd}",
    },
    SingleByte {
        names: &["cp1254", "cp5350", "windows-1254"],
        upper_half: "\
            €\u{fffd}‚ƒ„…†‡ˆ‰Š‹Œ\u{fffd}\u{fffd}\u{fffd}\
            \u{fffd}‘’“”•–—˜™š›œ\u{fffd}\u{fffd}Ÿ\
            \u{a0}¡¢£¤¥¦§¨©ª«¬\u{ad}®¯\
            °±²³´µ¶·¸¹º»¼½¾¿\
            ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ\
            ĞÑÒÓÔÕÖ×ØÙÚÛÜİŞß\
            àáâãäåæçèéêëìíîï\
            ğñòóôõö÷øùúûüışÿ",
    },
    SingleByte {
        names: &["cp1257", "cp5353", "windows-1257"],
        upper_half: "\
            €\u{fffd}‚\u{fffd}„…†‡\u{fffd}‰\u{fffd}‹\u{fffd}¨ˇ¸\
            \u{fffd}‘’“”•–—\u{fffd}™\u{fffd}›\u{fffd}¯˛\u{fffd}\
            \u{a0}\u{fffd}¢£¤\u{fffd}¦§Ø©Ŗ«¬\u{ad}®Æ\
            °±²³´µ¶·ø¹ŗ»¼½¾æ\
            ĄĮĀĆÄÅĘĒČÉŹĖĢĶĪĻ\
            ŠŃŅÓŌÕÖ×ŲŁŚŪÜŻŽß\
            ąįāćäåęēčéźėģķīļ\
            šńņóōõö÷ųłśūüżž˙",
    },
];
