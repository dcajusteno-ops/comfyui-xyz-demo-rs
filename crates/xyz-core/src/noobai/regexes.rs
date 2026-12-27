//! 对齐 `internal/noobai/engine.go` 的正则表。
//! Go 的 `\b` / `\s` 是 ASCII 语义，这里用 `(?-u:...)` 保持一致的词边界与空白类。

use std::sync::LazyLock;

use regex::Regex;

pub static TAG_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t\n\f\r]*,[ \t\n\f\r]*").expect("tag split regex"));
pub static PARENTHETICAL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\([^)]*\)").expect("parenthetical regex"));
pub static ROLE_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t\n\f\r]*[|,][ \t\n\f\r]*").expect("role split regex"));

pub static LEVEL_PATTERNS: LazyLock<Vec<(i32, Regex)>> = LazyLock::new(|| {
    vec![
        (
            4,
            Regex::new(r"(?-u:\b)(gangbang|group sex|orgy|double penetration|extreme|bestiality|mind break|ryona|guro|amputee|vore)(?-u:\b)")
                .expect("level 4 regex"),
        ),
        (
            3,
            Regex::new(r"(?-u:\b)(sex|fellatio|paizuri|handjob|masturbation|bondage|shibari|bdsm|sex toy|dildo|vibrator|onahole|cum|creampie|cunnilingus|anilingus|anal|vaginal|penetration|handcuffs|ball gag|leash|collar|blindfold|spread legs|legs up|straddling|fingering|deepthroat|irrumatio|after sex|used condom|condom)(?-u:\b)")
                .expect("level 3 regex"),
        ),
        (
            2,
            Regex::new(r"(?-u:\b)(nude|naked|topless|bottomless|nipples?|areolae?|exposed breasts|no bra|no panties|undressing|panties pull|cameltoe|bare buttocks|completely nude|shirt lift|apron only|micro bikini|see-through|wet clothes|wet shirt|panties aside)(?-u:\b)")
                .expect("level 2 regex"),
        ),
        (
            1,
            Regex::new(r"(?-u:\b)(bikini|swimsuit|lingerie|underwear|panties|bra|cleavage|underboob|sideboob|midriff|garter belt|thigh strap|bare shoulders|off-shoulder|short shorts|miniskirt|hot pants|slingshot swimsuit)(?-u:\b)")
                .expect("level 1 regex"),
        ),
    ]
});

pub static OUTFIT_STRONG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(uniform|serafuku|dress|kimono|yukata|hanfu|qipao|cheongsam|armor|bodysuit|leotard|swimsuit|maid|suit)(?-u:\b)")
        .expect("outfit strong regex")
});
pub static OUTFIT_ANY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(shirt|blouse|sweater|cardigan|hoodie|jacket|coat|blazer|skirt|pants|shorts|jeans|socks|thighhighs|stockings|pantyhose|boots|shoes|sandals|footwear|gloves|scarf|necktie|ribbon|bow|apron|vest|cape|cloak|uniform|serafuku|dress|kimono|yukata|hanfu|qipao|cheongsam|armor|bodysuit|leotard|swimsuit|bikini|lingerie|bra|panties|maid|suit|obi|gauntlets|sleeves|cuffs|capelet|shawl|beret|cap|veil|robe|turtleneck|camisole|sarong|headband|headwear|hat|corset|belt|sash|tassel|earrings|necklace|choker|armband|armlet|fishnets|garter|suspender|headphones)(?-u:\b)")
        .expect("outfit any regex")
});
pub static OUTFIT_TOP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(shirt|blouse|sweater|cardigan|hoodie|jacket|coat|blazer|top|sleeves|vest|crop top|tank top|camisole|turtleneck|capelet|robe)(?-u:\b)")
        .expect("outfit top regex")
});
pub static OUTFIT_BOTTOM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(skirt|pants|shorts|jeans|trousers|bloomers|leggings|sarong)(?-u:\b)")
        .expect("outfit bottom regex")
});
pub static COUNT_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(1girl|1boy|1other|[2-9]\+?girls|[2-9]\+?boys|solo|multiple girls|multiple boys|couple|group|male focus|female focus)$")
        .expect("count tag regex")
});
pub static STYLEISH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(twintails?|ponytail|braid|braids|bun|buns|updo|odango|bob cut|pixie cut|hime cut|drills?|ringlets|intakes|flaps|wolf cut|mullet|undercut|bowl cut|shaggy|spiked|antenna|bangs|sidelocks|ahoge|hair behind ear|hair over one eye|hair between eyes|hair spread out|swept back|side part|middle part)(?-u:\b)")
        .expect("styleish regex")
});
pub static HAIR_LENGTH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(very short|short|medium|long|very long|absurdly long|floor-length|shoulder-length|chin-length) hair$")
        .expect("hair length regex")
});
pub static HAIR_COLOR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(black|brown|blonde|white|grey|gray|blue|purple|pink|red|green|orange|silver|aqua|teal|yellow|gold|platinum|ash|light|dark|navy|turquoise|beige|lavender|lilac|violet|crimson|mint|rose|honey|strawberry|peach|olive|multicolored|two-tone|gradient|streaked|colored) hair$")
        .expect("hair color regex")
});
pub static EYE_COLOR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(black|brown|blonde|white|grey|gray|blue|purple|pink|red|green|orange|silver|aqua|teal|yellow|gold|amber|hazel|violet|lilac|crimson|multicolored|gradient|glowing|heterochromia) eyes$")
        .expect("eye color regex")
});
pub static HAIR_ACC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(hair bow|hair ribbon|hairband|headband|hairclip|hairpin|hair ornament|hair flower|kanzashi|maid headdress|nurse cap|beret|mini hat|halo|animal ears|cat ears|fox ears|rabbit ears|wolf ears|horns|pointy ears|flower crown|tiara|crown|santa hat)")
        .expect("hair acc regex")
});
pub static FEATURE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(fang|sharp teeth|freckles|dimples|mole|heterochromia|tail|wings|tattoo|scar|eyepatch|bandaid|stitches|spikes|single horn)(?-u:\b)")
        .expect("feature regex")
});
pub static TOP_WORDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(shirt|blouse|sweater|cardigan|hoodie|jacket|coat|cape|cloak|vest|uniform|serafuku|sailor shirt|tank top|crop top|tube top|camisole|bra)(?-u:\b)")
        .expect("top words regex")
});
pub static BOTTOM_WORDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(skirt|pants|jeans|shorts|slacks|leggings|bloomers|hakama|panties|bikini bottom|swimsuit bottom)(?-u:\b)")
        .expect("bottom words regex")
});
pub static DRESS_WORDS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?-u:\b)(dress|gown|qipao|cheongsam|hanfu|kimono|yukata|sari|toga|overalls)(?-u:\b)",
    )
    .expect("dress words regex")
});
pub static FOOTWEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(boots|shoes|high heels|sandals|sneakers|loafers|pumps|mary janes|slippers|flip-flops|geta|zori)(?-u:\b)")
        .expect("footwear regex")
});
pub static OPEN_EYES_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(wide-eyed|wide eyes|open eyes|staring|wide opened eyes)(?-u:\b)")
        .expect("open eyes regex")
});
pub static NUDE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(nude|naked|completely nude)(?-u:\b)").expect("nude regex")
});
pub static TOPLESS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)topless(?-u:\b)").expect("topless regex"));
pub static BOTTOMLESS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)bottomless(?-u:\b)").expect("bottomless regex"));
