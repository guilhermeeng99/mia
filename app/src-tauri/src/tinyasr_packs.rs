//! Optional recognizers pinned to the same revision as the base pair.
//! Both hashes cover the actual bytes (before and after decompression).
use crate::{
    model_files,
    stt_catalog::{GzipArchive, ModelFile},
};
use std::{collections::BTreeMap, path::Path};

macro_rules! pack {
    ($codes:expr,$name:literal,$compressed:literal,$archive_hash:literal,$size:literal,$hash:literal) => {
        (&$codes, ModelFile {
            file: concat!($name,".tzf"),
            url: concat!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/",$name,".tzf.gz"),
            sha256:$hash,size_bytes:$size,
            gzip:Some(GzipArchive {sha256:$archive_hash,size_bytes:$compressed}),
        })
    };
}

#[rustfmt::skip]
static PACKS: &[(&[&str],ModelFile)] = &[
    pack!(["am"], "am", 36730123, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827", 41182851, "a055c0c0e7b50a5ee20f1a7185f8da096138e3f6f863abac93cb2eae8f4b59e6"),
    pack!(["ar"], "ar", 31288180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3", 47732701, "9d7104277ee5cb5e6e2b66ad135ea1eea841ea43b1eb4108227e1ad47bcfaf41"),
    pack!(["be"], "be", 36771925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744", 41182431, "9a7deed4e0a6d5e9a6c700b4f50a450fccd0866c13aebea8cd6600aca3491e40"),
    pack!(["bg", "sr", "hr", "bs", "sl", "mk"], "bg-sr-hr-bs-sl-mk", 36792910, "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189", 41178617, "e368b3d48c6cf6d33f7b601eda3eed32c29240ac84ee03950daedcc41e4f9eb3"),
    pack!(["bn"], "bn", 35834382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", 40115488, "4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04"),
    pack!(["el"], "el", 35845004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", 40113843, "1812d4438bf59356ffc03658f2a6889b59a7dec00269f3735a0c7465e55c5c6a"),
    pack!(["km"], "en-km", 30127841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590", 34618350, "5ab914b9d8e694ebfbb97483e732b0988ba2921baf4d36ce65f75182ca8d92d1"),
    pack!(["fa"], "fa", 35815690, "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f", 40114515, "a80a02ad9ebf8d07b44ab748f7117a76406dab060b4db24d919095e4aab18d8e"),
    pack!(["fr", "de"], "fr-de", 32274593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", 37013290, "18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc"),
    pack!(["gu", "pa", "si", "or", "as"], "gu-bn-pa-si-or-as", 38290793, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d", 42788832, "51e11a0bd0b8f4d5ca1f5fd30211fb9f5f06e9de6a19a7a14af079e7c96bbab1"),
    pack!(["he"], "he", 37799563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", 42249722, "5e31c234cc34fa53237b0064ddf077f2d82379948b7897390817b63c9e6e02bf"),
    pack!(["hi", "mr", "ur"], "hi-mr-ur", 31845582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed", 42916681, "8b936c34c4aa1857425c016e5e304db87419129d3509835fd539ade5ddd4a133"),
    pack!(["hu", "fi", "et"], "hu-fi-et", 37774766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", 42240304, "0195c174615b8ebf537631b4d7e701afccb4267fbca371d0db6b58ab89790566"),
    pack!(["id", "ms"], "id-ms", 31307736, "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac", 37020915, "6cf71c6dff66da4e56b82cba4aa1b2042674cd3da3ba599e84e9fdf9b3533b3b"),
    pack!(["ja"], "ja", 38764152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", 43302166, "a26b9d0a81371d26fd8bb53feff6488051496d9843da86a74f5838dc560b6da8"),
    pack!(["ka", "hy"], "ka-hy", 36813389, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b", 41183471, "597b4283e5d0656afa6442e6e01d080370b4706e089fc518c429cc75a971d2df"),
    pack!(["kk", "ky"], "kk-ky", 37766858, "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12", 42249763, "10a4794ec58ad81a25be9e41e15c06f7a0e8fb567091730cdf69309a50a094fd"),
    pack!(["ko"], "ko", 37771646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", 42241406, "e35c44fd5da9f41daed7a7a2f18ef5cf3c00946a828de698258a28dce367dc4b"),
    pack!(["kmr", "ckb"], "ku", 36787158, "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8", 41178347, "0c0a05fb7876b20ebe3abbe58ccddf56f2294561bd75ee175e4a8939f26d20ca"),
    pack!(["lt", "lv"], "lt-lv", 36807639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", 41175992, "6b9cd898258b9e7eef85879e0b41a2af56e91ca6975aa5a570ef3e5f3b388148"),
    pack!(["mn"], "mn", 36715471, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295", 41184009, "499b413f1e53cedb90c535c62ed024622130e67bfe0762fcf4b8a075b583d32d"),
    pack!(["my"], "my", 35838550, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce", 40117529, "98a6517d220300f8fe9ff2a40b54097a0157149f2efbdf3bc453377b4c65ea09"),
    pack!(["nl", "sv", "no", "da", "is", "af", "nn"], "nl-sv-no-da-is-af", 38278216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", 42774575, "e1e95c3cee91f2c3f812ef772588260b91312858924b791976af831baa1604be"),
    pack!(["pl", "cs", "sk"], "pl-cs-sk", 31813763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd", 39697123, "85fe86f3c4dd21c290d8e564def1b3c0b45c92590a39f17baf3205d16189ca84"),
    pack!(["ro", "sq"], "ro-sq", 36809390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", 41175750, "4e87e1938a0ec5c6e709c9e8188cb206e70c85abaa02097ce4ea2d7e6da335bf"),
    pack!(["ta", "te", "kn", "ml"], "ta-te-kn-ml", 38749394, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853", 43324246, "f00f25e36f8c93b2fa5dc013551082da6084efc23154eab9f60aaf35500659e4"),
    pack!(["tg"], "tg", 36742394, "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69", 41182427, "1b08f1e609a6d5f92e7f1e38ef9177318736edba49846278df07078a0ae0fd21"),
    pack!(["th", "lo"], "th-lo", 36804870, "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8", 41183271, "2d80ed75a6ac3e7e7bf7a584f8ec3c879e82f100e5d0a5559147623e1764a42e"),
    pack!(["tk"], "tk", 36778359, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967", 41178490, "949368e54cf9627e7efb169359b4efbc371a05f72db30a0065d5cb939d579fac"),
    pack!(["tr", "az"], "tr-az", 31313496, "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78", 37020527, "7026d94521e77c9a85daa14a24a5b255cb27fce9455de2bb4d1c92a3ff2cd3e6"),
    pack!(["tt", "ba"], "tt-ba", 37754681, "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052", 42248672, "ec7282b816c9a8f2086b3ca97ee88a585f14b576c27fed3679b79039700b326c"),
    pack!(["uz"], "uz", 34192838, "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546", 39151265, "1d792a998e99f902e9fb5222efcbf9c0672bcd933f7b547f796dc5e29586058a"),
    pack!(["vi"], "vi", 36794068, "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe", 41179177, "6c4f2ad58ad6444bae8c636c98d0ed6ef8305f266bac5769d948dcb366ade31f"),
    pack!(["yue"], "yue", 39728127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e", 44359429, "a1976fee77ded43003a17bfd6c77645b264c79b3d09543e2bb07d26fa648132c"),
    pack!(["zh"], "zh", 37248428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59", 49852403, "77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd"),
];

pub fn optional(code: &str) -> Option<&'static ModelFile> {
    PACKS.iter().find(|(codes, _)| codes.contains(&code)).map(|(_, file)| file)
}

/// Names embedded in the weight headers differ from the UI/Whisper codes.
pub fn decoder_code(code: &str) -> &str {
    match code {
        "no" => "no-Bokmål",
        "nn" => "no-Nynorsk",
        "kmr" => "ku-Kurmanji",
        "ckb" => "ku-Sorani",
        _ => code,
    }
}

pub fn missing(dir: &Path) -> BTreeMap<&'static str, u64> {
    PACKS
        .iter()
        .filter(|(_, file)| !model_files::file_matches_size(&dir.join(file.file), file.size_bytes))
        .flat_map(|(codes, file)| {
            codes.iter().map(move |code| (*code, file.download_bytes().div_ceil(1 << 20)))
        })
        .collect()
}

pub fn delete(dir: &Path) -> Result<(), String> {
    for (_, file) in PACKS {
        model_files::delete(dir, std::slice::from_ref(file))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hindi_uses_one_shared_download() {
        assert_eq!(optional("hi").unwrap().file, "hi-mr-ur.tzf");
        assert!(std::ptr::eq(optional("hi").unwrap(), optional("ur").unwrap()));
        assert!(optional("en").is_none());
        assert_eq!(decoder_code("nn"), "no-Nynorsk");
    }

    #[test]
    fn packs_cover_unique_additional_languages() {
        let mut codes = std::collections::BTreeSet::new();
        for (langs, file) in PACKS {
            assert_eq!(file.sha256.len(), 64);
            assert_eq!(file.gzip.as_ref().unwrap().sha256.len(), 64);
            assert!(langs.iter().all(|code| codes.insert(code)));
        }
        assert_eq!(codes.len() + 6, crate::stt_catalog::TINYASR_LANGUAGES.len());
    }
    #[test]
    #[ignore = "requires all unpacked packs in MIA_TINYASR_DIR"]
    fn verify_pack_headers() {
        let dir = std::path::PathBuf::from(std::env::var("MIA_TINYASR_DIR").unwrap());
        for (langs, file) in PACKS {
            let path = dir.join(file.file);
            model_files::verify_file_sha256(&path, file.sha256).unwrap();
            let models =
                tinyasr::Models::load_file(path, dir.join(crate::stt_catalog::TINYASR_VAD_FILE))
                    .unwrap();
            for lang in *langs {
                assert!(
                    tinyasr::Transcription::new(&models, decoder_code(lang), 4).is_ok(),
                    "{lang}"
                );
            }
        }
    }
}
