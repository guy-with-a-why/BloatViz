use std::str::FromStr;

use strum::{EnumIter, IntoEnumIterator, IntoStaticStr, VariantNames};
use suggest::Suggest;
use tap::Conv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, VariantNames, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
#[non_exhaustive]
pub enum ColorBy {
    Random,
    Depth,
    Characters,
    SpecialCharacters,
    Vmsize,
    Filesize,
    Totalsize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, VariantNames, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
#[non_exhaustive]
pub enum SizeBy {
    Vmsize,
    Filesize,
    Totalsize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColorTheme {
    Huebow,
    Colorous(ColorousGradient),
}

impl ColorTheme {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Huebow => "huebow",
            Self::Colorous(inner) => inner.name(),
        }
    }

    pub fn all_variants() -> Vec<Self> {
        let mut out = vec![Self::Huebow];
        out.extend(
            ColorousGradient::all_variants()
                .iter()
                .copied()
                .map(Self::Colorous),
        );
        out
    }
}

// A macro to remove having to `match` on each variant of self for producing the gradients
// Creates:
//    An enum with given variants (Debug, Clone, Copy, PartialEq, Eq)
//    Methods on that enum:
//        name(self) -> &'static str
//        all_variants() -> &'static [Self]
//        eval_rational(self, usize, usize) -> colorous::Color
//        eval_continuous(self, f64) -> colorous::Color
macro_rules! make_colorous {
    ( $s:ident; $($name:ident $con:ident $strname:literal),+ $(,)? ) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[non_exhaustive]
        pub enum $s {
            $(
                $name
            ),+
        }

        impl $s {
            fn name(self) -> &'static str {
                match self {
                    $(
                        Self::$name => $strname
                    ),+
                }
            }

            fn all_variants() -> &'static [Self] {
                &[
                    $(
                        Self::$name
                    ),+
                ]
            }

            #[must_use] pub fn eval_rational(self, i: usize, n: usize) -> colorous::Color {
                #[allow(non_snake_case)]
                match self {
                    $(
                        Self::$name => colorous::$con.eval_rational(i, n)
                    ),+
                }
            }

            #[must_use] pub fn eval_continuous(self, f: f64) -> colorous::Color {
                #[allow(non_snake_case)]
                match self {
                    $(
                        Self::$name => colorous::$con.eval_continuous(f)
                    ),+
                }
            }
        }
    };
}

make_colorous! {ColorousGradient;
    // Multihue
    Turbo TURBO "turbo",
    Viridis VIRIDIS "viridis",
    Inferno INFERNO "inferno",
    Magma MAGMA "magma",
    Plasma PLASMA "plasma",
    Cividis CIVIDIS "cividis",
    Warm WARM "warm",
    Cool COOL "cool",
    CubeHelix CUBEHELIX "cube-helix",
    // Sweep
    BlueGreen BLUE_GREEN "blue-green",
    BluePurple BLUE_PURPLE "blue-purple",
    GreenBlue GREEN_BLUE "green-blue",
    OrangeRed ORANGE_RED "orange-red",
    PurpleBlue PURPLE_BLUE "purple-blue",
    PurpleRed PURPLE_RED "purple-red",
    RedPurple RED_PURPLE "red-purple",
    YellowGreenBlue YELLOW_GREEN_BLUE "yellow-green-blue",
    YellowGreen YELLOW_GREEN "yellow-green",
    YellowOrangeBrown YELLOW_ORANGE_BROWN "yellow-orange-brown",
    YellowOrangeRed YELLOW_ORANGE_RED "yellow-orange-red",
    // Sequential
    Blues BLUES "blues",
    Greens GREENS "greens",
    Greys GREYS "greys",
    Oranges ORANGES "oranges",
    Purples PURPLES "purples",
    Reds REDS "reds",
    // Diverging
    BrownGreen BROWN_GREEN "brown-green",
    PurpleGreen PURPLE_GREEN "purple-green",
    PinkGreen PINK_GREEN "pink-green",
    PurpleOrange PURPLE_ORANGE "purple-orange",
    RedBlue RED_BLUE "red-blue",
    RedGrey RED_GREY "red-grey",
    RedYellowBlue RED_YELLOW_BLUE "red-yellow-blue",
    RedYellowGreen RED_YELLOW_GREEN "red-yellow-green",
    Spectral SPECTRAL "spectral",
    // Cyclical
    Rainbow RAINBOW "rainbow",
    Sinebow SINEBOW "sinebow",
}

impl FromStr for ColorBy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        for e in Self::iter() {
            let name = e.conv::<&'static str>();
            if name == s {
                return Ok(e);
            }
        }
        if let Some(sugg) = Self::VARIANTS.suggest(s) {
            Err(format!("did you mean '{sugg}'?"))
        } else {
            Err("unknown value".to_owned())
        }
    }
}

impl FromStr for SizeBy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let size_append = format!("{s}size");
        for e in Self::iter() {
            let name = e.conv::<&'static str>();
            if name == s || name == size_append {
                return Ok(e);
            }
        }
        if let Some(sugg) = Self::VARIANTS
            .suggest(s)
            .or_else(|| Self::VARIANTS.suggest(&size_append))
        {
            Err(format!("did you mean '{sugg}'?"))
        } else {
            Err("unknown value".to_owned())
        }
    }
}
