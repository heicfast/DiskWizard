# REF-SIGNATURES — Reference format-identification surface (signatures, registries, grammars, filters)

> Phase-0 read, extraction agent E. Source corpus: `/home/z/my-project/repos/DiskWizard_research` (read-only).
> Every table below is machine-reproduced from the shipped config file (no hand transcription); hex strings are verbatim.
> Errata applied: `re-workspace/artifacts/CORRECTIONS.md` rows #5 (FileFilter recount) and #9 (EUUserData consumer) — see §5.7 and §7.
> Corpus re-verified 2026-12-02 against heicfast/DiskWizard_research @ 0a2f26a (re-upload of easeus-drw-research, same content; the re-upload de-brands file names, content identical — BUILDPE/EaseUS-x64/→BUILDPE/DiskWizard-x64/ and EUUserData→DWUserData, both md5s re-verified identical at the renamed paths); 26/27 corpus citations resolve (24 by cited path + 2 via that de-branding rename; 1 unresolved: re-workspace/artifacts/CORRECTIONS.md, absent from the re-upload); checksums verified.

## 1. raw_signs.json — the RAW extension-signature database (the crown jewel)

### 1.1 File identity and location

- Exact path (main install tree): `og-codebase/raw_signs.json` — i.e. at the product install root, NOT inside `config/`. md5 `bd6aef646edff8eadd62397f5e794c29`, 35342 bytes.
- WinPE copy `og-codebase/BUILDPE/EaseUS-x64/raw_signs.json` is byte-identical (same md5) — one canonical dataset ships twice.
- 139 top-level entries (one per extension), 199 header signs, 62 tail signs, 46 extensions carry a `tail` block.

### 1.2 JSON schema (every field + semantics)

```
{
  "<ext>": {                    // extension key, lowercase, no dot (e.g. "ifo")
    "header": {
      "signs": [ "<offset>,<HEXBYTES>,<confidence>", ... ]
    },
    "tail": {                   // present in 46 of 139 entries
      "signs": [ "<offset>,<HEXBYTES>,<confidence>", ... ]
    },
    "min": <bytes>,             // minimum plausible file size
    "max": <bytes>              // maximum plausible file size
  }, ...
}
```

Field semantics:

- `signs[]` — each sign is a 3-tuple string: decimal byte **offset** from the start of the candidate (header) or from the end (tail), the **hex byte string** to compare at that offset, and a **confidence** in [0.50, 1.00]. Multiple signs per block are alternative magics (any hit matches); longer/more specific signs carry higher confidence.
- `header` block — magics matched at/near the file start; `tail` block — magics matched at/near the file end (footer detection → exact file END for formats with a crisp trailer).
- `min`/`max` — size gate in bytes; observed value sets: min ∈ {1, 100, 1024, 10240}, max ∈ {51200, 204800} (i.e. two size classes: 1–50 KB and 10–200 KB).
- Confidence range over all 261 signs: 0.50–1.00.

### 1.3 The algorithm that loads and applies it (code citations)

Load path (verified first-hand in `re-workspace/reversed/ghidra-searchdll/RAWSearchDLL_decompiled.c`):

- Loader = `FUN_18001ea40` (defined @ :23765). It opens `std::ifstream("raw_signs.json")` via `FUN_1800098d0` at **:23836**, then `seekg(0,end)` / `tellg` (size) / `seekg(0,begin)` / `read` of the whole file (:23868-23890), then parses it with the hand-rolled DOM/token reader `FUN_180057b80` + token helpers `FUN_180021460` / `FUN_180021380` (:23895). This is a **dedicated istream JSON reader — NOT tinyxml2 and NOT neb::CJsonObject** for this file (both classes exist in the binary but serve other configs): `rawsearch-carving--deep-dive.md` §3 (correction vs. the family doc) and §6 ledger row "raw_signs.json istream load + tokenizer | 23836-23900".
- Per extension the loader reads `"min"` (3-char key `DAT_18006b04c`, used @ :23987) and `"max"` (`DAT_18006b048`, @ :24040) as JSON numbers, accepting either the integer form (DOM node type 3) or the double form (type 4) (:24070-24095). String-key spellings confirmed in the retdec secondary decompile `re-workspace/reversed/ci-multitool/searchdll/RAWSearchDLL/retdec_decompiled.c` :30133 `"min"` / :30309 `"max"` / :30428 `"header""/"tail"` / :30478 `"signs"`.
- Header/tail blocks are parsed by `FUN_18001f460` — called twice per extension: flag=1 → `"header"` (:24106), flag=0 → `"tail"` (:24108). Inside, it iterates the `"signs"` array (:24305) and hands each sign string to `FUN_18001e510` (defined @ :23522).
- `FUN_18001e510` splits the sign string on `,` (`FUN_180021570` with separator `DAT_18006b014`, :23613-23614; fewer than 2 fields ⇒ entry rejected), parses field 0 as a decimal offset (digit loop, :23625-23645), and hex-decodes field 1 into a byte vector via `FUN_18001d930` (:23675). The parsed records are stored per-extension into maps (`FUN_180022610` header-map @ :24100; `FUN_180022920` max-map @ :24111 and min-map @ :24116, keyed by the extension string).

Application semantics (documented; scan-time consumer function not pinned — see §9):

- `re-workspace/artifacts/SearchDLL/rawsearch-carving--deep-dive.md` §3: raw_signs.json is layer 1 of a three-layer pipeline; the JSON drives header/tail signature scanning with "Header+tail+size-gate confidence combination" ranking overlapping candidates (e.g. `ifo` `0,44564456,0.96`).
- `re-workspace/artifacts/config-files/config-data-reference.md` §raw_signs.json: "Confidence values 0.50-1.00 per signature; combined header+tail scoring ranks overlapping carves. Size bounds (min/max) prune absurd candidates."
- `re-workspace/artifacts/SearchDLL/rawsearchdll--analyser-registry-census.md` §5: the C++ magic-key registry is consulted FIRST; the JSON signs serve extensions WITHOUT dedicated analysers (e.g. itc2, prproj, nes, rpgmvo, apk, blp, resw...). `architecture/05-scan-engine-architecture.md` §6: "Signature DB (raw_signs.json): {ext: {header/tail}} signatures for size bounds, size gates".
- Runtime per-extension gating: `config/RawConfig.ini` (`[Filter]` FORMAT=1/0), loaded through the same ini machinery (deep-dive §4, "loaded at line 13133").

### 1.4 FULL 139-entry table (verbatim from `og-codebase/raw_signs.json`)

Format of each sign: `offset,HEXBYTES,confidence` — reproduced exactly as shipped (leading offset is decimal; hex is the on-disk byte string).

| # | ext | header signs | tail signs | min (B) | max (B) |
|---:|---|---|---|---:|---:|
| 1 | itc2 | 2,011c69746368000000020000000200000002000000006172747700000000,1.00 | — | 1 | 51200 |
| 2 | cpr | 8,4e554e44524f4f54,0.54 | 1,01000000000000000400000006466c61677300000100000000000000,0.69 | 10240 | 204800 |
| 3 | flp | 0,464c6864060000000000,0.56 | 17,5c4400000000,0.65; 17,5c440000000000,0.55; 5,5c440000000000,0.51 | 10240 | 204800 |
| 4 | ifo | 0,44564456,0.96; 0,445644564944454f2d,0.90; 0,445644564944454f2d56,0.84 | — | 10240 | 204800 |
| 5 | zdct | 0,fffe2200240024002400,0.79; 0,fffe22002400240024002f00,0.62 | 46,0d000a00,0.57; 44,22000d000a00,0.52 | 1 | 51200 |
| 6 | loggz | 0,1f8b080000000000020a,1.00 | — | 1024 | 51200 |
| 7 | prproj | 0,1f8b08000000000000,0.96; 0,1f8b080000000000000a,0.79 | 32,3e0a3c2f5072656d696572,0.77 | 10240 | 204800 |
| 8 | sample | 0,23212f62696e2f73680a,0.50 | — | 1 | 51200 |
| 9 | master | 0,3c2540204d617374657220,0.91 | — | 1 | 51200 |
| 10 | map | 0,7b2276657273696f6e223a,0.55 | — | 1 | 51200 |
| 11 | plist | 0,3c3f786d6c2076657273696f6e3d22312e,0.75 | — | 1 | 51200 |
| 12 | lrf | 4,66747970,1.00; 3,206674797069736f6d0000020069736f6d6973,0.77 | — | 1 | 51200 |
| 13 | pckgdep | 0,4152493800000000,0.98 | 42,4a484e3800000000,1.00 | 1 | 51200 |
| 14 | apk | 0,504b0304,0.59 | 28,504b050600000000,0.94 | 1 | 51200 |
| 15 | xsl | 0,3c3f786d6c207665727369,0.70; 0,3c3f786d6c2076657273696f,0.64 | — | 1 | 51200 |
| 16 | rpgmvo | 0,5250474d56000000000301,1.00; 0,5250474d560000000003010000000000,0.91 | — | 1 | 51200 |
| 17 | nes | 0,4e45531a,0.99 | 36,4420202020202020202020,1.00 | 1 | 51200 |
| 18 | blp | 0,424c503201000000,0.56 | — | 1 | 51200 |
| 19 | pdb | 0,4d6963726f736f66742043,0.74; 0,4d6963726f736f667420432f432b2b204d,0.65 | — | 1 | 51200 |
| 20 | resw | 0,3c726f6f743e0d0a20203c,0.92; 0,3c726f6f743e0d0a20203c6461746120,0.82; 0,3c726f6f743e0d0a20203c64617461206e,0.77 | 0,6520696e20757365722773204f6e654472,0.79 | 1 | 51200 |
| 21 | rs | 0,4d5a90000300000004000000ffff0000b8000000000000004000000000000000,0.68 | — | 1 | 51200 |
| 22 | lnk | 0,4c0000000114020000000000c000,0.91 | — | 1 | 51200 |
| 23 | shx | 0,4175746f4341442d383620,0.51 | — | 1 | 51200 |
| 24 | fbx | 0,4b617964617261204642582042696e,0.86 | 34,f85a8c6adef5d97eece90c,0.89 | 1 | 51200 |
| 25 | php | 0,3c3f706870,0.79 | — | 1 | 51200 |
| 26 | sig | 0,3c3f786d6c2076657273696f,0.54 | — | 1 | 51200 |
| 27 | lrprev | 24,6865616465720000707972616d6964203d20,0.83 | 46,ffd7ffd9,1.00 | 1 | 51200 |
| 28 | dotx | 0,504b03041400,0.60 | 28,504b0506000000,0.96; 28,504b050600000000,0.89 | 1 | 51200 |
| 29 | hxt | 0,efbbbf3c3f786d6c207665,0.54 | 36,0d0a3c2f48656c70,0.97; 36,0d0a3c2f48656c70544f43,0.82 | 1 | 51200 |
| 30 | mf | 0,4d616e69666573742d56657273,0.70 | 46,0d0a0d0a,0.68 | 1 | 51200 |
| 31 | mht | 0,46726f6d3a20,0.58 | — | 1 | 51200 |
| 32 | xlsm | 30,5b436f6e74656e745f547970,0.73 | 28,504b0506000000,0.92; 28,504b050600000000,0.80 | 1 | 51200 |
| 33 | tbres | 0,7b002200540042004400610074006100530074006f007200,0.80; 0,7b002200540042004400610074006100530074006f0072006500,0.68 | 6,74006900,0.75; 0,690063006100740069006f006e00500072006f007000,0.70; 0,690063006100740069006f006e00500072006f0070006500,0.65; 0,690063006100740069006f006e00500072006f00700065007200,0.60 | 1 | 51200 |
| 34 | shp | 2,270a00000000000000,0.70 | — | 1 | 51200 |
| 35 | dpv | 0,d0cf11e0a1b11ae100000000000000,0.50; 24,3e000300feff09000600,0.50 | — | 1 | 51200 |
| 36 | config | 0,3c3f786d6c207665727369,0.70 | — | 1 | 51200 |
| 37 | pem | 0,2d2d2d2d2d424547,0.69; 0,2d2d2d2d2d424547494e20,0.65 | 44,2d2d2d2d,0.53 | 1 | 51200 |
| 38 | jsonlz4 | 0,6d6f7a4c7a343000,0.67 | — | 1 | 51200 |
| 39 | class | 0,cafebabe00,0.80 | — | 1 | 51200 |
| 40 | msi | 0,d0cf11e0a1b11ae100000000000000,0.68 | — | 1 | 51200 |
| 41 | vob | 10,0189c3f8,0.86; 10,0189c3f8000001,0.79 | — | 10240 | 204800 |
| 42 | bundle | 0,556e697479465300000000,0.67; 12,352e782e7800,0.65 | — | 1 | 51200 |
| 43 | pmpd | 0,efbbbf3c3f786d6c2076657273696f6e3d,1.00 | 10,496e666f3e0d0a,0.61 | 1 | 51200 |
| 44 | mum | 0,3c3f786d6c2076657273,0.64; 0,3c3f786d6c2076657273696f6e3d2231,0.60; 0,3c3f786d6c2076657273696f6e3d22312e,0.57 | — | 1 | 51200 |
| 45 | indd | 0,0606edf5d81d46e5bd31efe7fe74b71d44,0.95 | 14,4154545200000000000000780000007800000000000000,1.00 | 1 | 51200 |
| 46 | jfif | 0,ffd8ffe000104a464946,0.78; 0,ffd8ffe000104a46494600,0.73 | — | 100 | 51200 |
| 47 | opal | 0,fffe3c003f0078006d006c00200076006500720073006900,0.95 | 0,6f006c0069006300790044006500660069006e00690074006900,0.89 | 1 | 51200 |
| 48 | skp | 0,fffeff0e53006b00650074006300680055007000,0.94; 0,fffeff0e53006b006500740063006800550070002000,0.88 | — | 1 | 51200 |
| 49 | fxp | 8,4650436800000001,0.79 | — | 1 | 51200 |
| 50 | store | 0,08fee3b5800610091a,0.55 | — | 1 | 51200 |
| 51 | qmlc | 0,7176346364617461,0.85 | 45,0100000000,0.50 | 1 | 51200 |
| 52 | qm | 0,3cb86418caef9c95cd211c,0.98; 0,3cb86418caef9c95cd211cbf,0.65 | 43,8800000002,0.53 | 1 | 51200 |
| 53 | final | 0,ff060000734e6150705900,0.95 | — | 1 | 51200 |
| 54 | woff2 | 0,774f4632,0.80; 0,774f46320001000000,0.60 | 25,4c6963656e73653a20313830392d4f4147,0.56 | 1 | 51200 |
| 55 | torrent | 0,64383a616e6e6f756e6365,0.82 | — | 1 | 51200 |
| 56 | xmp | 0,3c783a786d706d65746120786d6c6e733a,0.57 | — | 100 | 51200 |
| 57 | osl | 0,766f6964206d785f,0.88 | 45,0d0a7d0d0a,0.63 | 1 | 51200 |
| 58 | tgz | 0,1f8b0800,0.63 | — | 1024 | 51200 |
| 59 | man | 0,efbbbf3c,0.80; 0,efbbbf3c3f786d6c207665,0.76; 0,efbbbf3c3f786d6c207665727369,0.63; 0,efbbbf3c3f786d6c2076657273696f6e3d,0.59 | — | 1 | 51200 |
| 60 | cap | 0,d4c3b2a102000400000000,0.91 | — | 1 | 51200 |
| 61 | odl | 0,454246474f4e4544,0.88 | — | 1 | 51200 |
| 62 | resjson | 0,7b0d0a202022,0.88 | — | 1 | 51200 |
| 63 | crd | 0,255044462d312e,0.51 | — | 1 | 51200 |
| 64 | pm | 0,7061636b61676520,0.62 | — | 1 | 51200 |
| 65 | bank | 8,46455620464d54200800,0.82; 8,46455620464d5420080000,0.76; 8,46455620464d542008000000,0.50 | — | 1024 | 51200 |
| 66 | flac | 0,664c614300000022,0.94 | — | 1024 | 51200 |
| 67 | cpl | 12,ffff0000b800000000000000,0.51 | — | 1 | 51200 |
| 68 | sfk | 0,5346504b010000004000,0.73 | — | 1024 | 51200 |
| 69 | sys | 0,4d5a90000300000004000000ffff0000b800000000000000,0.55; 0,4d5a90000300000004000000ffff0000b8000000000000004000000000000000,0.52 | — | 1 | 51200 |
| 70 | cpi | 0,48444d5630313030000000,0.86 | — | 10240 | 204800 |
| 71 | ctb | 0,50494146494c4556455253494f4e5f322e,0.68 | — | 1 | 51200 |
| 72 | default | 0,3c636f6e66696775726174696f6e3e0d0a,0.70 | — | 1 | 51200 |
| 73 | thmx | 30,5b436f6e74656e745f5479,0.87; 26,130000005b436f6e74656e745f5479,0.66 | 28,504b0506000000,0.59; 28,504b050600000000,0.52 | 1 | 51200 |
| 74 | prj | 4,43535b22,0.77 | — | 1 | 51200 |
| 75 | pri | 26,ffff000000005b6d726d5f6465636e5f,0.68 | — | 1 | 51200 |
| 76 | sqm | 0,4d53514d78000000,0.65; 0,4d53514d78000000000000,0.58 | — | 1 | 51200 |
| 77 | pfm | 6,436f7079726967687420,0.71 | — | 1 | 51200 |
| 78 | tn3 | 0,ffd8ffe000104a464946000101000001000100,1.00 | — | 1 | 51200 |
| 79 | a | 0,213c617263683e0a,0.55 | — | 1 | 51200 |
| 80 | tmb | 6,45786966000049492a0008,0.55 | — | 100 | 51200 |
| 81 | pcap | 0,d4c3b2a10200,1.00 | — | 1 | 51200 |
| 82 | odlsent | 0,454246474f4e4544,0.87; 0,454246474f4e4544030000,0.55 | — | 1 | 51200 |
| 83 | afm | 0,5374617274466f6e744d65,0.96 | — | 1 | 51200 |
| 84 | nib | 0,62706c6973743030d4,0.60 | 25,02000000000000,0.62; 24,0202000000000000,0.52 | 1 | 51200 |
| 85 | sbx | 2,270afffffe7000000000000000,0.94 | — | 1 | 51200 |
| 86 | moff | 0,4d4f46463803000000000200,0.98; 0,4d4f46463803000000000200000000000000,0.52 | — | 10240 | 204800 |
| 87 | cue | 0,52454d20,0.54 | — | 10240 | 204800 |
| 88 | opa | 0,fffe3b002f002f0020005f006c006300690064003d002200,1.00 | 40,22000d000a000d000a00,1.00 | 1 | 51200 |
| 89 | crash | 0,56657273696f6e3d340a496e636964656e,0.56 | — | 1 | 51200 |
| 90 | ewc2 | 0,5746433524000000050000,1.00 | — | 1 | 51200 |
| 91 | tflite | 4,54464c33,0.81 | 26,0c000c000b00000000000400,0.97 | 1 | 51200 |
| 92 | lrv | 4,66747970,0.77 | 14,0300000038646234326436393463636334313837,0.80 | 10240 | 204800 |
| 93 | xlsb | 30,5b436f6e74656e745f547970,0.68; 26,130008025b436f6e74656e745f547970,0.58 | 28,504b050600000000,0.76 | 1 | 51200 |
| 94 | cont | 0,50005f0043006f006e0074005f000a436f6e740a0a000000,1.00 | 14,2e0070006d007000640000001400,0.51 | 1 | 51200 |
| 95 | fst | 4,06000000,0.63; 0,464c686406000000,0.59 | — | 1024 | 51200 |
| 96 | xbf | 20,78000000,0.74; 12,020000000100000078000000,0.58 | — | 1 | 51200 |
| 97 | pfb | 6,252150532d41646f626546,0.83 | 0,3030303030303030,0.72; 9,3030303030,0.72; 9,303030303030,0.60; 0,3030303030303030303030303030,0.57 | 1 | 51200 |
| 98 | icns | 0,69636e7300,0.58 | — | 100 | 51200 |
| 99 | scp | 0,5b47656e6572616c5d0d0a,0.50 | — | 1 | 51200 |
| 100 | wpl | 4,6c2076657273696f6e3d22,0.85; 0,3c3f77706c207665727369,0.85; 0,3c3f77706c2076657273696f6e3d22312e,0.80 | 38,3e0d0a3c,0.65; 30,20203c2f626f64793e0d0a3c,0.54 | 10240 | 204800 |
| 101 | log1 | 28,06000000,0.90; 32,01000000,0.82; 28,060000000100000020000000,0.77 | 38,2e004c004f00470031000000,1.00 | 1 | 51200 |
| 102 | elm | 1,2e302e322e,0.95; 0,342e302e322e343032320a,0.75 | — | 1 | 51200 |
| 103 | peak | 0,5049464600,0.58; 0,50494646000100c800,0.51 | — | 1024 | 51200 |
| 104 | pf | 0,4d414d04,0.58 | — | 1 | 51200 |
| 105 | node | 24,4000000000000000,0.90; 0,4d5a90000300000004000000ffff0000b8000000000000004000000000000000,0.60 | 30,2e0074006d0070002e006e006f00,1.00 | 1 | 51200 |
| 106 | acb | 13,2400240024002f0063006f006c006f0072006200,0.64 | 42,7370666c,0.73 | 1 | 51200 |
| 107 | avif | 4,66747970617669,0.86; 4,6674797061766966000000,0.81; 4,667479706176696600000000,0.63 | 0,0700040000003031303001a0030001000000ffff0000,0.53 | 100 | 51200 |
| 108 | jst | 0,7b7b23206465662e646566696e6974696f,1.00 | — | 1 | 51200 |
| 109 | sth | 0,7b22747265655f73697a65,0.96 | — | 1 | 51200 |
| 110 | moi | 19,0100000000000000,1.00 | — | 10240 | 204800 |
| 111 | kc | 3,070a000000636300,0.84 | — | 1 | 51200 |
| 112 | amr | 0,2321414d52,0.87; 0,2321414d520a,0.74; 0,2321414d520a3c,0.56 | — | 1024 | 51200 |
| 113 | ttc | 0,7474636600,0.82 | — | 1 | 51200 |
| 114 | hyb | 0,6879ad6200000000180000,0.99 | 45,0101010201,0.62 | 1 | 51200 |
| 115 | evtx | 0,456c6646696c6500,0.55 | — | 1 | 51200 |
| 116 | xbm | 0,23646566696e6520,0.93 | — | 100 | 51200 |
| 117 | sqlite | 0,53514c69746520666f726d,0.92 | 31,111d0515190f0f776f7264,1.00 | 1 | 51200 |
| 118 | msf | 0,2f2f203c212d2d203c6d64623a6d6f726b,0.80 | — | 1 | 51200 |
| 119 | aapp | 0,3c4170706c69636174696f6e20786d6c,0.93; 0,3c4170706c69636174696f6e20786d6c6e,0.87 | 34,0d0a3c2f4170706c6963,0.94; 34,0d0a3c2f4170706c696361,0.87 | 1 | 51200 |
| 120 | qmltypes | 0,696d706f7274205174517569636b2e746f,0.95 | — | 1 | 51200 |
| 121 | poc | 0,504f43504235fd01,1.00 | — | 1 | 51200 |
| 122 | schema | 0,57696e646f777353656172636809436f6e,0.59 | 7,7353796e6f6e796d732e,0.64 | 1 | 51200 |
| 123 | icc | 36,61637370,0.50 | — | 100 | 51200 |
| 124 | save | 26,0e00000073637265,0.60 | 28,504b0506000000,0.64 | 1 | 51200 |
| 125 | ado | 5,02ffffffffffff000000,0.90 | — | 1 | 51200 |
| 126 | dds | 0,444453207c000000,0.93; 0,444453207c0000000710,0.63 | — | 1 | 51200 |
| 127 | ott | 26,080000006d696d65,0.82; 26,080000006d696d6574797065,0.74; 26,080000006d696d65747970656170,0.69; 22,30000000080000006d696d65,0.61; 14,e4119229300000,0.56; 14,e41192293000000030000000080000006d696d6574797065,0.53 | 7,4d4554412d494e462f6d616e6966657374,0.62 | 1 | 51200 |
| 128 | appinfo | 3,0100000001000000,0.84 | 18,2069636f6e3a,0.63 | 1 | 51200 |
| 129 | al | 0,23204e4f54453a204465726976,0.86; 0,23204e4f54453a2044657269766564,0.77; 0,23204e4f54453a20446572697665642066,0.62 | — | 1024 | 51200 |
| 130 | uasset | 0,c1832a9e,0.52 | 46,c1832a9e,0.58 | 1 | 51200 |
| 131 | tlb | 8,04000000ffff0000b8000000000000004000000000000000,0.78; 0,4d5a90000300000004000000ffff0000b8000000000000004000000000000000,0.71 | — | 1 | 51200 |
| 132 | m3u | 0,23455854,0.64; 0,234558544d3355,0.60; 0,234558544d33550d0a,0.55 | — | 10240 | 204800 |
| 133 | opus | 0,4f676753000200000000,0.51 | — | 1024 | 51200 |
| 134 | appicon | 28,89504e470d0a1a0a0000000d,1.00 | — | 100 | 51200 |
| 135 | ocx | 12,ffff0000b800000000,0.63; 0,4d5a90000300000004000000ffff0000b8000000000000004000000000000000,0.58 | 45,2e70646200,0.57 | 1 | 51200 |
| 136 | xaml | 0,efbbbf3c,0.68 | — | 1 | 51200 |
| 137 | crwl | 40,300030003000,0.84; 40,3000300030003000,0.65 | 24,090034003200390034003900360037003200,0.88 | 1 | 51200 |
| 138 | iss | 0,5b496e7374616c6c536869656c64,0.87; 0,5b496e7374616c6c536869656c64205369,0.81 | — | 1 | 51200 |
| 139 | sgi | 0,59464649000000000100000018000000,0.71 | — | 100 | 51200 |

## 2. The dual-registry u16 magic-key model

Source: `re-workspace/artifacts/SearchDLL/raw-dual-registry--u16-magic-keys.md` (all rows below are doc claims from that artifact, [CODE]-tagged unless noted).

- **What the second registry is**: besides the u32 4CC magic table (§3 below), the registry builder `FUN_180004320` (`RAWSearchDLL_decompiled.c` :2517-2918) installs a second key family keyed by the **first two magic bytes read as a little-endian u16**. 39 u16 keys were decoded, e.g. 0x2125 `%!` PostScript/EPS, 0x4D42 `BM` BMP (FileBMPAnalyser), 0x4D4D `MM` TIFF big-endian (the `II` twin rides the 4CC table), 0x534D `MS` MS Money, 0x4C46 `FL` FLV, 0x683C `<h` / 0x483C `<H` / 0x213C `<!` HTML/XML families, 0x8B1F `1F 8B` gzip, 0xFFF1 AAC ADTS, sync ranges 0xFFF2-0xFFFF (12 MPEG audio syncs) and 0xFFE2-0xFFE7 (6 MPEG Layer I/II variants), 0xF9FF MPEG-2 audio extension sync, 0x0100 structure-code, 0x0000 default/fallback chain head.
- **How the two are consulted**: both key families chain to the same `IRawFileAnalyser` implementations. Per `raw-dual-registry--u16-magic-keys.md` §1: "the carve dispatch tries the u16 magic-key first (cheap) then falls through to the 4CC table and signature DB (raw_signs.json)" — the two-table part is [CODE], the dispatch ORDER is marked [INFERRED] in the doc. Registry mechanics (§4): `FUN_18000ac20` = find-or-create keyed node, `FUN_18000ac70` = append analyser to the node chain; analysers alloc 0x20/0x38 bytes; every fresh analyser carries the 0xFFFFFFFF "unassigned" sentinel ID until the concrete ID lands; chains allow multiple analysers per key (e.g. the GZ pair RawSpeed::GZAnalyzer + FileGZAnalyser).
- **Analyser numeric IDs** (same doc §3, the `*(u32*)(obj+1)` assignments at +4 after the vftable qword): 0x0B BMP FileBMPAnalyser, 0x19 DXF BruteForce::CDXFAnalyser, 0x1B EPS BruteForce::CEPSAnalyser, 0x1F gzip RawSpeed::GZAnalyzer/FileGZAnalyser, 0x27 MS Access RawSpeed::CMDBAnalyser, 0x28 MS Money FileMNYAnalyser, 0x2A QuickTime BruteForce::MovAnalyzer, 0x2D AAC ADTS BruteForce::CADTSAnalyser, 0x5A FLV Brance::FLVAnalyser, 0x38 PST FilePSTAnalyser, 0x3A RAR4 RawSpeed::RARAnalyser, 0x7C HEIC RawFormat_xjq::HEICAnalyser (last two from `analyser-granular-batch1--pst-rar-mkv-heic.md` §5).

## 3. The analyser registry census — per-family architecture and entry points

Source: `re-workspace/artifacts/SearchDLL/rawsearchdll--analyser-registry-census.md` + the six family artifacts + `rawsearch-carving--deep-dive.md`.

### 3.1 DLL exports and registry plumbing (entry points with addresses)

| Export | What it does | Citation |
|---|---|---|
| `EUCreateRAWSearcher` | `new(0x160)` → `FUN_18000bba0` = CRAWSearchController ctor (352-byte controller, no FS metadata state) | rawsearch-carving--deep-dive.md §1 (verified at decompile :72122-72230) |
| `EUCreateRAWSearcherForCellTest` | constructs controller statically into `DAT_180096240` (_Init_thread_header/footer once-init + atexit), `FUN_18000c650` binds the fake test device — in-house unit-test harness (`CRawFileCellTestStorageDevice` RTTI, 112 vftable refs) | deep-dive §1; :72142-72165 |
| `EUGetAnalyserList` / `EUGetAnalyserMap` / `EUGetAnalyserMultimap` | three projections of the ONE global registry singleton (`FUN_180006a80`): list = all analysers (`FUN_180006b20`), map = magic→first-match (`FUN_180006b00`), multimap = magic→ALL matches for signature collisions (4 JPG magics; TIFF `II*` also claimed by camera-RAW analysers) (`FUN_180006b10`) | census §1; deep-dive §1; :72170-72205 |
| `GetRawUserInfoMap` | returns `FUN_180001350()+0x90` — per-scan carve-statistics map, NOT user signatures (erratum #9, see §7) | deep-dive §1; :72209-72219 |

Registry construction: `std::map<uint32 fourcc_magic, Analyser*>` RB-tree, decoded at decompile :1560-1700 (`FUN_18000acf0` = _Tree::_Insert, `FUN_18000ad50` = rebalance/rotate); each node value allocates 0x18 bytes, installs the base `IRawFileAnalyser` vftable then the concrete class vftable, then a numeric format code (e.g. 0x71 for DMG) (census §2). 106 instantiated analyser classes / 182 RTTI types / 488 vftable references (census header + §4).

### 3.2 The u32 4CC magic-key table (70 unique keys)

Reproduced from `rawsearchdll--analyser-registry-census.md` §3 (keys are LE DWORDs of the file's first 4 bytes; chains marked "—" are ambiguous in the static initializer):

| Magic bytes | Hex key | Format | Chain |
|---|---|---|---|
| `FF D8 FF E0/E1/DB/EE` | 0xe0ffd8ff, 0xe1ffd8ff, 0xdbffd8ff, 0xeeffd8ff | JPEG (JFIF/EXIF/quant-reset/Photoshop) | JPG std::map dispatch (4 magics) |
| `%PDF` | 0x46445025 | PDF | BruteForce::PdfAnalyzer |
| `MM\x00* / II*\x00 / IIU\x00` | 0x2a004d4d, 0x2a4949, 0x554949 | TIFF (both byte orders + TIFF/EP) | BruteForce::TiffAnalyzer |
| `IIRO / IIRS / MMOR` | 0x4f524949, 0x53524949, 0x524f4d4d | Olympus ORF (3 variants) | camera-RAW chain |
| `FUJI` | 0x494a5546 | Fujifilm RAF | camera-RAW chain |
| `II\x1a\x00 / MM\x1a\x00` | 0x1a4949, 0x1a4d4d | Minolta MRW (both orders) | FileMRWAnalyser |
| `BZh1` | 0x31685a42 | bzip2 stream (DMG payload) | Brance::DMGAnalyser → FileDMGAnalyser |
| `FOVb` | 0x62564f46 | Foveon/Sigma X3F | Brance::X3FAnalyser → FileX3FAnalyser |
| `<?xm / BOM< / <svg` | 0x6d783f3c, 0x3cbfbbef, 0x6776733c | XML(+BOM)/SVG | HTML/SVG chain |
| `00 00 01 B3 / 00 00 01 BA` | 0xb3010000, 0xba010000 | MPEG-PS start codes | MPEG chain |
| `OggS` | 0x5367674f | Ogg container | Brance::OGGAnalyser → CFileOggAnalyser |
| `.RMF` | 0x464d522e | RealMedia | Brance::RM_RMVBAnalyser → FileRM_RMVBAnalyser |
| `06 0E 2B 34` | 0x342b0e06 | MXF (SMPTE KLVP prefix) | Brance::MXFAnalyser |
| `30 26 B2 75` | 0x75b22630 | ASF/WMA/WMV | BruteForce::CAsfAnalyser |
| `\x20\x20 0\x0D` | 0xd302020 | MPEG audio frame sync variant | MPEG audio chain |
| `MAC ` | 0x2043414d | Monkey's Audio (APE) | BruteForce::CAPEAnalyser |
| `SQLi` | 0x694c5153 | SQLite database | DB chain |
| `C5 D0 D3 C6` | 0xc6d3d0c5 | dBase/DBF | DB chain |
| `AC10` | 0x30314341 | AutoCAD DWG (R13+) | BruteForce::CDWGAnalyser |
| `GIF8` | 0x38464947 | GIF | BruteForce::CGifAnalyser |
| `MThd` | 0x6468544d | Standard MIDI | RawSpeed::MIDAnalyser → FileMIDAnalyser |
| `\x89PNG` | 0x474e5089 | PNG | RawSpeed::PNGAnalyser → FilePNGAnalyser |
| `8BPS` | 0x53504238 | Photoshop PSD | FilePSDAnalyser |
| `{\rtf` | 0x74725c7b | RTF | RawSpeed::RTFAnalyser → FileRTFAnalyser |
| `Pain` | 0x6e696150 | Paint Shop Pro | RawSpeed::PSPAnalyser → FilePSPAnalyser |
| `Rar!` | 0x21726152 | RAR | RawSpeed::RARAnalyser → FileRARAnalyser |
| `Stuf` | 0x66757453 | StuffIt | RawSpeed::SITAnalyser → FileSITAnalyser |
| `E4 52 5C 7B` | 0x7b5c52e4 | LZH arc | LZH chain |
| `wpg` | 0x677077 | WordPerfect Graphics | RawSpeed::WpgAnalyser |
| `JMF6` | 0x36464d4a | JMF6 container | ZIP/Dbx cluster region |
| `CF AD 12 FE` | 0xfe12adcf | MS-DOS exec/compound variant | — |
| `F7 89 34 2C` | 0x2c3489f7 | Windows thumbnail/repair variant | — |
| `PK\x03\x04` | 0x04034b50 | ZIP local header | FileZIPAnalyser |
| `\xFF WPC / D7 CD C6 9A` | 0x435057ff, 0x9ac6cdd7 | WordPerfect | FileWPDAnalyser |
| `01 00 09 00` | 0x90001 | Windows thumbnail cache | — |
| `00 01 00 00 / 00 02 00 00` | 0x100, 0x20000 | ICO / CUR | FileICOAnalyser |
| `RIFF` | 0x46464952 | RIFF (AVI/WAV sub-dispatch by form type) | Brance::RIFFAnalyser → FileRIFFAnalyser |
| `!BDN` | 0x4e444221 | Bentley/BDN document | — |
| `D0 CF 11 E0` | 0xe011cfd0 | OLE compound (DOC/XLS/PPT/MSI) | FileOLEAnalyser → FileLowDocAnalyser |
| `DB A5 2D 00 / 94 A6 2E 00` | 0x2da5db, 0x2ea694 | Windows Help / old MS | FileHLPAnalyser cluster |
| `3F 5F 03 00` | 0x35f3f | Nikon NEF/other | — |
| `FORM` | 0x4d524f46 | IFF (AIFF/ILBM) | CFileAIFAnalyzer (→ FileAUAnalyser cluster) |
| `CPT7/CPT8/CPT9` | 0x37545043, 0x38545043, 0x39545043 | Corel PhotoPaint (3 generations) | RawSpeed::CPTAnalyser |
| `MSCF / mscf` | 0x4643534d, 0x6663736d | MS CAB (both cases — duplicate keys, no case-folding) | FileCABAnalyser |
| `.snd` | 0x646e732e | Sun/NeXT AU | FileAUAnalyser |
| `1A 45 DF A3` | 0xa3df451a | EBML → Matroska/MKV/WebM | FileMKVAnalyser |
| `ITSF` | 0x46535449 | CHM (InfoTech Storage File) | FileCHMAnalyser |
| `\x00 MRM` | 0x4d524d00 | AN MRW-variant | FileMRWAnalyser cluster |

(Census §3 also lists numeric keys 0x81, 0x1cd, 0x11c, 0x10000, 0x35f3f, 0xfe12adcf ... for format-version/length-prefixed structures — ICO sizes, MTS/ADTS sync.)

### 3.3 The six analyser families (what each does)

All six family docs share the evidence base: vftable census over `RAWSearchDLL_decompiled.c` (80,614 lines, 1,921 functions). Class rosters are reproduced verbatim below.

| Family | Roster | Role (doc description) | Source |
|---|---|---|---|
| **BruteForce::** | 24 classes / 20 analysers: ADTS, APE, ASF, DWG, DXF, EPS, FCPEvt, FH11, GIF, M2TS, MTS, MP3 (MP3Analyzer), Jpeg, Mov, Pdf, Tiff (+ FileInfo pairs) | Frame-sync scanners for formats without internal indexes — signature+structure walking with no directory index | rawsearchdll--family-bruteforce.md |
| **RawSpeed::** | 20 classes; analyser roster (15): CMDB, CPT, Dbx, GZ, HTML, MID, New3DS, One, PNG, PSP, RAR, RTF, SIT, TAR, Wpg | Index-first carving school — archive/indexed formats in RawSpeed-library naming style (namespace is homage, not library code; HTML/One/MDB/Dbx are not RawSpeed formats) | rawsearchdll--family-rawspeed.md; census §4 |
| **Brance::** | 22 classes; roster (12): CRW, DMG, FLV, LZH, MPG, MXF, OGG, OfficeTagFromXML, RIFF, RM_RMVB, SVG, X3F | Media/Apple-ecosystem containers by developer "Brance" | rawsearchdll--family-brance.md |
| **RawFormat_xjq::** | 8 classes; roster (5): CommonRaw, HEIC, JP2, M1V, MOBI (+ FileInfo pairs) | Newest-generation formats by developer "xjq" (Chinese pinyin initials); CommonRaw is the shared RAW-photo base | rawsearchdll--family-xjq.md |
| **File\*Analyser (1st gen)** | 47 classes — File3DS, File3GP, FileAU, FileBMP, FileCAB, FileCHM, FileCPT, FileCRW, FileDMG, FileEMF, FileFCPEVENT, FileFLV, FileGZ, FileHLP, FileHTM, FileICO, FileJPG, FileLZH, FileLowDoc, FileMDB, FileMID, FileMKV, FileMNY, FileMP3, FileMPG, FileMRW, FileOLE, FileONE, FilePDF, FilePNG, FilePSD, FilePSP, FilePST, FileRAR, FileRIFF, FileRM_RMVB, FileRTF, FileSIT, FileSVG, FileSWF, FileTAR, FileTIF, FileTTF, FileWMF, FileWPD, FileX3F, FileZIP | Original flat-named analysers; dual role — primary for their formats AND legacy fallback validators for the modern generation | rawsearchdll--family-filegen.md |
| **Special/standalone + infra** | 29 classes: AEP, C7ZIP, CFileAAC, CFileAIF, CFileOgg, CGPX, CHFP, CHIK, CJsonObject, CNeedRawMgr, COSP, CPOS, CRAWSearchController, CRawFileCellTestStorageDevice, CRawFileInfo, CVCF, CZeroEndRawFileInfo, IRawFileAnalyser, ISpecialRawFileAnalyser, MemPool(T), XML\* (tinyxml2: XMLAttribute/XMLComment/XMLDeclaration/XMLDocument/XMLElement/XMLNode/XMLText/XMLUnknown) | Un-namespaced modern analysers (niche formats: GPX, VCF, 7Z, AEP, HIK, OSP/POS, HFP) + engine infrastructure (controller, test harness, result types, embedded tinyxml2 + neb CJsonObject) | rawsearchdll--family-special.md |

Two-generation chain design (census §2): every format has a modern namespaced analyser and, where one exists, a legacy `File*Analyser` fallback — when the modern analyser rejects a candidate the chain falls to the legacy implementation before giving up ("two independent validators must both fail before a match is discarded"). RawConfig.ini (`config/RawConfig.ini`, 34 toggles per erratum #5) maps onto the standalone niche analysers (CHFP/CHIK/COSP/CPOS/CVCF/AEP) as their on/off switches (`filtering-priority--config-layer.md` §4).

## 4. Grammar validators — structural checks beyond magic

Eight per-format validators are documented with code-level citations; plus the generic header/tail/min-max/confidence rules from §1.3. Every rule below is [CODE]-tagged in its source doc.

### 4.1 ZIP central-directory walk — `rawsearchdll--zip-analyser-carving.md` (FUN_1800176e0 main, FUN_1800176b0 probe, FUN_180045690 per-entry parser; decompile :18290-18560)

- Entry magics — all three ZIP structures can anchor the carve: `0x04034b50` PK\x03\x04 local header (sanity: version_needed ≤ 10 at offset +8 ushort; extradata/flags field at +0x1a in [1, 0x102]), `0x02014b50` PK\x01\x02 central-directory entry (preferred anchor), `0x06054b50` PK\x05\x06 EOCD. Anything else → reject.
- Walk: iterate structures sequentially (CD entry / LFH / EOCD); first non-ZIP structure ends the archive; per-entry parser reads name-len +0x1c, extra-len +0x1e, comment-len +0x20 (CD), sizes and offsets; **carve size = SUM of parsed entries** (exact, not guessed); entry names accumulate into a list merged via FUN_1800173f0 (the UI shows the archive's inner inventory).
- End handling: after the walk breaks, extend through zero padding sector-aligned (align DOWN to sector boundary), stop when a sector's LAST 16 BYTES (4 dwords at s-4/-8/-12/-16) are non-zero, cap at **0x500001 ≈ 5.24 MB** of padding.
- Status contract: `0x48` = full carve with central directory; `0xd` = indexless zip (only local headers found) — presented differently by the UI.

### 4.2 PST — `analyser-granular-batch1--pst-rar-mkv-heic.md` §1 (validator FUN_180041eb0)

Format byte at header+0x0A: 0x0E ⇒ ANSI PST, size = u32 @ +0xA8; 0x17 ⇒ Unicode PST, size = u32 @ +0xB8; anything else ⇒ accept with 1 MiB floor (0x100000). Type-ID 0x38.

### 4.3 RAR4 — same doc §2 (validator FUN_180012bb0; walk FUN_180012d00)

`*(u32*)buf == 0x21726152` ("Rar!") AND `*(u16*)(buf+4) == 0x071A` AND `buf[6] == 0x00` (RAR 4.x) ⇒ type 0x3A. RARRawFileInfo (0x128 alloc): [+0x1B]=7, [+0x22]=7 version bounds, [+0x23]=0x40000000 flags, [+0x24 u16]=0x101; the walk carries a 272-byte filename buffer for entry-name reconstruction. RAR5 (signature "Rar!\x1A\x07\x01\x00") rides the 4CC/fallback tables — [INFERRED] in the doc.

### 4.4 MKV/WebM EBML vint parser — same doc §3 (FUN_180016c70)

Complete EBML variable-length-integer decoder: (1) vint length = count leading zero bits from mask 0x80 downward, max 8 bytes; (2) value = strip marker bit, shift in n-1 payload bytes; (3) element bounds: header size (id_len+size_len+4) + value ≤ 0x200 else reject; (4) DocType discrimination with constants 0x6D626577 ("webm") and 0x67805318. The only analyser with a true variable-length-integer grammar — self-describing element sizes survive fragmentation.

### 4.5 HEIC/HEIF — same doc §4 (validator ~:21278)

ftyp brand == 0x68656963 ("heic") ⇒ accept type-ID 0x7C, label L"HEIC"; HEIF-family brands (mif1/heif...) ⇒ label normalized to L"HEIF". HEICRawFileInfo (0x128 alloc): {flags=0, ver=0, [0x124]=0, dword@+0x18=0x7C}.

### 4.6 PDF — `rawsearch-carving--deep-dive.md` §3 (decompile :41230-41233)

`(*param_2 == 0x46445025) && (param_2[1] == '-')` then `%PDF-x.y` version parse (FUN_180035e00 = PDF analyser factory, registered under key 0x46445025 at :1578/:16128).

### 4.7 JPEG — `rawsearch-carving--deep-dive.md` §3/§6 (decompile :39653)

Marker walk including the 0xC0 SOF dimension check with 8-bit precision: `bVar1 == 0xc0 && pbVar25[4] == 8`; JPEG keys 0xe0/e1/db/eeffd8ff (TIFF-family analyser FUN_180037b50 reused for the II/MM/IU/IRO byte-order variants per deep-dive §2).

### 4.8 WPG — `rawsearchdll--analyser-registry-census.md` §6.2

Magic 0x677077 (`wpg`) re-validated inside the WPG FileInfo constructor (`local_18 = 0x677077; if (*param_2 == 0x677077) → size 0x45`) — defence-in-depth: registry magic + internal re-validation.

### 4.9 Header-size sanity / footer/size cross-checks (generic layer)

- Header+tail+size-gate confidence combination ranks overlapping candidates; min/max prune absurd candidates (§1.3 citations).
- Two-generation dual validation: modern analyser rejection falls through to legacy `File*Analyser` before discarding (census §2).
- Brute-force school: for formats with no crisp tail, keep consuming until the grammar breaks, reporting the last valid position as the file size — "more false-positive tail, no premature truncation" (deep-dive §5).
- Index-first school: wherever a format has an internal index (ZIP CD, RAR, TAR, 7z, CHM ITSF, MKV EBML/Cues, PST) the engine walks it for exact sizes (zip-analyser-carving.md §5).

## 5. FileFilter.xml — the result category tree

### 5.1 Structure and attributes

Root `<xml RootName="All types" Selected="2" iconIndex="-1">`; 8 `<FileCategory>` children in document order (iconIndex = display order):

| # | Category | iconIndex | icon (ShowComment) | Label (UI text) | FileType groups | <Extention> count |
|---:|---|---:|---|---|---|---:|
| 1 | Graphic | 0 | file.jpeg | common image files or digital camera photos, such as JPG, etc. | TIFF Graphics file(.tif.tiff.epx.nef.arw) (28); Graphic (292) | 320 |
| 2 | Document | 1 | file.pmd | common document files, such as Word, Excel, PDF files, etc. | Document (432) | 432 |
| 3 | Email | 2 | file.eml | common emails from Outlook or Outlook Express, such as pst, dbx, etc. | Email (19) | 19 |
| 4 | Audio | 3 | file.wav | common audio files, such as MP3, WMA, etc. | Audio (281) | 281 |
| 5 | Video | 4 | file.WMA | common video files, such as digital camera recordings. | Video (217) | 217 |
| 6 | Other | 5 | file.dll | other files such as archives. | Other (0) | 0 | IsMutex=1 |
| 7 | Archive | 6 | file.zip | . | Archive (219) | 219 |
| 8 | Bookmarks | 7 | file.bookmarks | . | Bookmarks (1) | 1 |

Notes: the XML tag is `<Extention>` — the typo is in the shipped XML itself (config-data-reference.md). `Selected` appears as a CHILD element on some categories (value 2 = checked; 0 = unchecked; config-data-reference.md reads the same state model on nodes). "Other" (iconIndex 5, IsMutex=1) has zero extensions — it is the catch-all bucket, excluded from the mutually-exclusive checkbox semantics of the other categories.

### 5.2 Counts and the CORRECTIONS.md erratum #5 reconciliation

- Mechanical recount (this session, `xml.etree` parse of `og-codebase/FileFilter.xml`): **8 FileCategory / 1489 `<Extention>` elements / 1481 unique extensions (case-insensitive)**. Per-category: Graphic 320 (TIFF/RAW group 28 + general 292), Document 432, Email 19, Audio 281, Video 217, Other 0, Archive 219, Bookmarks 1.
- CORRECTIONS.md #5 corrected the original census (8/1,489) to "8 categories / **1,481** extensions": 1,481 is the UNIQUE-extension count; the raw element count is 1,489. Both numbers are consistent once de-duplicated — the 8 duplicated extensions (case-insensitive) are: .ari (Graphic+Archive), .gz, .insp, .insv, .jar, .md, .uzip, .xz (Archive/Document duplicates within/across categories).

### 5.3 FULL category → extension listing (verbatim, document order)

**Graphic :: TIFF Graphics file(.tif.tiff.epx.nef.arw)** (28 extensions):

`.tif;.tiff;.epx;.nef;.nrw;.arw;.cr2;.sr2;.raw;.rw2;.dng;.raf;.crw;.dcr;.kdc;.erf;.3fr;.mef;.pef;.srw;.orf;.mrw;.mdc;.ptx;.x3f;.mos;.cr3;.heic`

**Graphic :: Graphic** (292 extensions):

`.ai;.xbm;.odi;.oti;.pct;.pic;.png;.psd;.pwl;.qti;.icns;.rwl;.sgi;.srf;.tga;.exr;.fff;.fpx;.gif;.hdr;.ico;.jpg;.jpf;.jpe;.jpx;.mnc;.mpo;.bmp;.jpeg;.svg;.max;.indd;.dxf;.hpgl;.hp;.hpg;.plt;.skf;.dgn;.cdr;.dcd;.dcf;.eps;.emf;.fmz;.fzb;.fh10;.fh11;.fh9;.fh7;.fh8;.shp;.gue;.gmp;.jp2;.lwo;.lws;.gdb;.mb;.mix;.vss;.vst;.pcx;.scr;.psp;.ppm;.pgm;.pbm;.hcr;.biz;.qxp;.qxd;.qxb;.qxl;.qpt;.cad;.sdr;.sdt;.swi;.tcw;.wmf;.xar;.dib;.jfif;.exif;.pod;.ufo;.cgm;.pict;.cmx;.cur;.ani;.clk;.3mf;.afphoto;.albm;.apm;.blend;.bpn;.c4d;.cpt;.djvu;.cinemadng;.dpx;.fh3;.gpr;.heif;.idml;.iiq;.indb;.indl;.insp;.inx;.jnb;.lrcat;.lox;.ma;.mdp;.mp;.pla;.pln;.ps;.psb;.skp;.spp;.stl;.tpl;.vsd;.vwx;.webp;.x3i;.xcf;.xd;.xhw;.zbr;.zpr;.gsd;.run;.2bp;.3d;.3d2;.3d4;.3da;.3df;.3dl;.3dm;.3dmf;.8pbs;.8xi;.adc;.afx;.agif;.agp;.aic;.apng;.arr;.artwork;.asat;.blz;.bm2;.cag;.cal;.cals;.cam;.cd2;.cd5;.cdg;.cdx;.ce;.ch3;.cil;.cin;.cit;.cpc;.cpd;.csm;.ct;.cut;.cv5;.cvg;.cvi;.cvs;.cvx;.design;.dpp;.dtw;.ecw;.fac;.face;.fal;.fbm;.fxg;.gfb;.gim;.gmbck;.gpd;.graffle;.gro;.grob;.gry;.ic1;.ic2;.ic3;.icb;.icn;.icon;.ilbm;.imj;.incx;.int;.iv;.j2c;.j2k;.jas;.jb2;.jfi;.jia;.jif;.jiff;.jng;.jpc;.jpd;.jtf;.jxr;.mng;.ncr;.neo;.pc1;.pc2;.pc3;.pcd;.pdd;.pdg;.pdn;.pe4;.pi1;.pi2;.pi3;.pi4;.pi5;.pi6;.pictclipping;.pix;.pm;.pntg;.pp5;.ppf;.pwp;.pws;.pwt;.px;.pxm;.pxr;.ray;.rgb;.ric;.rif;.rix;.scg;.sci;.scp;.scu;.sfw;.shg;.si;.sun;.taac;.tjp;.tn1;.tn2;.tn3;.tny;.vff;.vna;.wbd;.wbz;.wdp;.xpm;.yaodl;.ydl;.amp;.insp;.thm;.aae;.dsc;.clip;.dds;.csl;.pfl;.hdp;.appicon;.avif`

**Document :: Document** (432 extensions):

`.addin;.sln;.vcproj;.mat;.db;.sketch;.jks;.psafe3;.prc;.hlp;.riff;.gpx;.plist;.mobi;.muse;.key;.pps;.ppt;.pptx;.xls;.xlsx;.numbers;.pages;.doc;.docx;.pdf;.txt;.rtf;.pmd;.p65;.ppj;.zdp;.ctw;.cpg;.shw;.rpt;.d2s;.epub;.ftw;.paf;.fdr;.fdt;.ff7;.fzd;.jtd;.jlb;.wk3;.wk1;.wk2;.wk4;.wks;.fm3;.wb1;.123;.lwp;.mps;.xla;.xlt;.one;.mpp;.pub;.puz;.dot;.asd;.wri;.wps;.sim;.odt;.ods;.qpw;.dsn;.std;.wpd;.wcm;.wpt;.wpg;.xml;.xsl;.xms;.nib;.opf;.ncx;.iso9660;.lzh;.qcf;.bkf;.rfb;.rdb;.afz;.sitx;.accdb;.mdb;.adp;.mny;.jis;.docm;.dotx;.dotm;.xps;.mht;.mhtml;.wtf;.xlsm;.xlsb;.xltx;.xltm;.csv;.prn;.slk;.xlam;.pptm;.potx;.potm;.pot;.thmx;.ppsx;.ppsm;.ppam;.ppa;.odp;.htm;.html;.chm;.lrc;.mof;.3ds;.fcpevent;.hwp;.1cd;.afdesign;.als;.amb;.anx;.bok;.celtx;.cfb;.cs;.cst;.cwk;.cxt;.db3;.dmf;.dpdoc;.ebml;.eaf;.elfo;.emb;.enl;.eot;.epb;.ess;.ewd;.fb2;.fdx;.fmp12;.fos;.fp7;.ged;.geo;.gp3;.gp4;.gp5;.gps;.gsm;.h;.iba;.ibank;.icash;.ics;.ipynb;.jtdc;.jtt;.jttc;.kdb;.kdbx;.keychain;.layout;.lnk;.lyx;.m;.mindnode;.mm;.mmap;.msg;.myo;.notebook;.odg;.olk14msgsource;.olk15message;.opj;.pcbdoc;.pcblib;.pem;.pgd;.pld5;.prjpcb;.prproj;.pss;.pts;.ptf;.ptxp;.qbb;.rfi;.rp;.rph;.rvt;.sbk;.schdoc;.schlib;.scpt;.sda;.sdc;.sdw;.sh3d;.sldprt;.storedata;.sud;.sxc;.sxd;.sxi;.sxw;.swift;.tex;.textclipping;.tib;.trec;.vbs;.vcf;.vdi;.vsdx;.webloc;.woff;.woff2;.xib;.xlr;.xmcd;.xmind;.xmp;.1st;.abw;.ans;.asc;.ascii;.bbs;.bdp;.bean;.bib;.bna;.boc;.cod;.crwl;.dbt;.dgs;.dne;.dox;.dx;.etx;.euc;.faq;.fbl;.fdf;.fft;.flr;.gpn;.gthr;.hht;.hs;.htc;.hz;.iil;.ipf;.jp1;.klg;.knt;.kon;.kwd;.latex;.lbt;.lis;.lit;.lnt;.log;.lp2;.lst;.ltr;.lue;.luf;.lxfml;.lyt;.me;.mell;.mellel;.mnt;.mw;.mwd;.mwp;.nfo;.notes;.now;.nwctxt;.ocr;.odif;.odo;.ofl;.openbsd;.opml;.ort;.ott;.p7s;.pfx;.pjt;.prt;.psw;.pvj;.pvm;.pwi;.rad;.readme;.rft;.rst;.rtd;.rtfd;.rtx;.rzn;.safetext;.sam;.save;.scw;.sls;.sms;.extentions;.stw;.sty;.tab;.text;.thp;.tlb;.tm;.tmd;.u3i;.unauth;.unx;.utf8;.utxt;.wbk;.wn;.wp;.wp4;.wp5;.wp6;.wp7;.wpa;.wpl;.wpw;.wsd;.wsh;.xlf;.xy;.xy3;.xyp;.xyw;.ybk;.yml;.zw;.ac5;.ac6;.art;.brk;.can;.comicdoc;.dtp;.fax;.fil;.fm;.fs;.fxm;.icml;.ifc;.ildoc;.ind;.pm3;.pm4;.pm5;.pm6;.xdw;.xif;.c;.cpp;.eddx;.pos;.vpj;.osp;.hfp;.wfp;.drp;.dwt;.dwg;.ttf;.json;.chk;.js;.bak;.url;.manifest;.css;.inf;.hwpx;.py;.srt;.xlb;.php;.cfg;.java;.config;.enc;.old;.md;.inp;.pek;.sqlite;.pdb;.resjson;.qm;.opa;.jst;.nes;.icc;.class;.blp;.bundle;.uasset;.map`

**Email :: Email** (19 extensions):

`.efx;.eml;.jfx;.emlx;.chat;.pst;.edb;.mbx;.bkl;.bks;.bms;.nsf;.pab;.dbx;.mbox;.email;.idx;.imapmbox;.sdm`

**Audio :: Audio** (281 extensions):

`.ogg;.aifc;.ngrr;.aiff;.aif;.aa;.au;.ra;.ul;.ulw;.wav;.wax;.wma;.nvf;.ram;.smf;.snd;.kar;.mid;.aax;.amr;.bwf;.caf;.dls;.cdda;.m4a;.mp3;.m4p;.mp1;.mp2;.midi;.3gp2;.asx;.cwp;.dss;.dvf;.flp;.sc4;.lso;.oog;.ogm;.oga;.rns;.sib;.lib;.cda;.rmx;.vqf;.voc;.s3m;.xm;.mtm;.far;.it;.acc;.ac3;.ape;.dts;.flac;.m1a;.m2a;.mka;.mpa;.tta;.tak;.kpl;.smpl;.a52;.cue;.dtswav;.rmi;.stm;.umx;.mac;.mp3pro;.mpc;.mp+;.aac;.alp;.awb;.cpr;.ds2;.ens;.idf;.mus;.rfl;.rpp;.rx2;.zrv;.sesx;.act;.chord;.dct;.odm;.rng;.saf;.sct;.dsf;.nap;.sid;.smp;.u;.aa3;.abc;.acm;.afc;.akp;.al;.alaw;.amz;.aob;.apf;.apl;.at3;.atrac;.aud;.cfa;.cidb;.cmf;.copy;.ddt;.dewf;.df2;.dfc;.dig;.dmsa;.dmse;.drg;.dsm;.dsp;.dwd;.ear;.efa;.efe;.efk;.efq;.efs;.efv;.emd;.emp;.emx;.esps;.f2r;.f32;.f3r;.f64;.fls;.fsm;.fzf;.fzv;.g721;.g723;.g726;.gig;.gpk;.hma;.iff;.imf;.imp;.ins;.iti;.its;.jam;.k25;.k26;.kin;.kit;.kmp;.koz;.krz;.ksc;.ksf;.kt2;.kt3;.ktp;.l;.la;.lqt;.lvp;.lwv;.m4r;.ma1;.med;.miniusf;.mlp;.mmf;.mmm;.mmp;.mo3;.mpga;.mpu;.mp_;.msv;.mt2;.mte;.mti;.nki;.nra;.nrt;.nsa;.nst;.ntn;.nwc;.oma;.omg;.ove;.pna;.ppc;.ppcx;.pvc;.qcp;.r1m;.rax;.rbs;.rex;.rmf;.rmj;.rmm;.rso;.rts;.sb;.sdat;.seg;.sf;.sf2;.sfk;.sfl;.shn;.sng;.sou;.sppack;.sprg;.spx;.sseq;.ssnd;.stx;.svx;.sw;.swa;.syh;.syw;.syx;.td0;.tfmx;.thx;.toc;.tsp;.txw;.ub;.ulaw;.usf;.usflib;.uw;.uwf;.vag;.val;.vc3;.voi;.vox;.vpm;.vrf;.vyf;.w01;.wave;.wfb;.wow;.wrk;.wus;.wv;.xa;.xmf;.xmi;.xrns;.xsb;.zvd;.zvr;.musx;.gp;.mui;.opus;.crd`

**Video :: Video** (217 extensions):

`.nev;.aep;.hik;.wmp;.aaf;.mlv;.mxf;.ipt;.wmv;.wmx;.wvx;.vfw;.qtl;.sdv;.mov;.mpe;.mpg;.avi;.cel;.dif;.flc;.fli;.flv;.qt;.ts;.rm;.wm;.dv;.mp4;.3g2;.3gp;.m4v;.mpeg;.asf;.mts;.m2ts;.hdtv;.m1v;.vro;.fla;.fbx;.ogv;.ogx;.vod;.rmvb;.dat;.wtv;.rpm;.rt;.smi;.smil;.m2p;.m2t;.m2v;.mp2v;.mpv2;.pva;.tp;.tpr;.m4b;.mpeg4;.f4v;.vob;.amv;.bik;.braw;.csf;.divx;.evo;.ivm;.mkv;.mod;.pmg;.scm;.tod;.vp6;.webm;.xlmv;.m3u;.pls;.qpl;.swf;.3gpp2;.ari;.arx;.crm;.dir;.dxr;.fcp;.r3d;.ivr;.pvr;.yuv;.box;.mgv;.3mm;.3p2;.60d;.ajp;.arf;.avd;.bdmv;.bin;.bix;.bmk;.bs4;.bsf;.byu;.camrec;.clpi;.cpi;.cvc;.d2v;.d3v;.dav;.dce;.dck;.ddat;.dlx;.dmb;.dmsm;.dmss;.dnc;.dpg;.dream;.dsy;.dv-avi;.dv4;.dvdmedia;.dvr-ms;.dvx;.eye;.fbr;.fbz;.flh;.gts;.gvi;.gvp;.hdmov;.hkm;.ifo;.iva;.ivf;.ivs;.lsf;.lsx;.m15;.m1pg;.m21;.m4e;.m75;.mjp;.mjpg;.mmv;.mnv;.modd;.moff;.moi;.moov;.movie;.mp4v;.mpg2;.mpv;.mtv;.mys;.nsv;.pgi;.pmf;.pxv;.qtm;.qtz;.rcproject;.rec;.rms;.roq;.rum;.rv;.sbt;.scn;.sfvidcap;.smk;.smv;.str;.svi;.tivo;.tp0;.tpd;.tvs;.vc1;.vcr;.vcv;.vdo;.vem;.vf;.vgz;.vid;.viv;.vivo;.vp3;.wp3;.xfl;.xvid;.zm1;.zm2;.zm3;.zmv;.insv;.3gpp;.lrv;.insv;.exo;.h264;.jdr;.wlmp;.media;.rsv;.lrf`

**Other :: Other** (0 extensions — catch-all).

**Archive :: Archive** (219 extensions):

`.abcddb;.tax;.tax2015;.enex;.olm;.pkg;.ipa;.itl;.zip;.rar;.ttc;.otf;.pfa;.pfb;.pexe;.sys;.dll;.dmg;.7z;.7zip;.gz;.gzip;.arj;.cab;.iso;.jar;.msi;.rar5;.tar;.xz;.diz;.dsv;.cmz;.j;.ltz;.mcz;.ppz;.sar;.y;.4mp;.c01;.a00;.a01;.a02;.ace;.ain;.alz;.apz;.ar;.arc;.arh;.ari;.ark;.axx;.b64;.ba;.bh;.boo;.bz;.bz2;.bzip;.bzip2;.c00;.c02;.car;.cb7;.cbr;.cbt;.cbz;.cp9;.cpgz;.dar;.dd;.deb;.dgc;.dist;.ecs;.efw;.epi;.f;.fdp;.gca;.gzi;.ha;.hbc;.hbc2;.hbe;.hki;.hki1;.hki2;.hki3;.hpk;.hyp;.ice;.ipg;.ipk;.ish;.ita;.jar;.jgz;.jic;.kgb;.lbr;.lemon;.lha;.lnx;.lqr;.lz;.lzm;.lzma;.lzo;.lzx;.md;.mint;.mou;.mpkg;.oar;.p7m;.pack;.package;.pae;.pak;.paq6;.paq7;.paq8;.par2;.pbi;.pcv;.pea;.pet;.pf;.pim;.pit;.piz;.pup;.pwa;.qda;.r0;.r00;.r01;.r02;.r03;.r1;.r2;.r30;.rev;.rk;.rnc;.rp9;.rte;.rz;.rzs;.s00;.s01;.s02;.s7z;.sdn;.sea;.sen;.sfs;.sfx;.sh;.shar;.shk;.shr;.spt;.sqx;.sqz;.gz;.taz;.tbz;.tbz2;.tg;.tgz;.tlz;.tlzma;.txz;.tz;.uc2;.uzip;.uha;.uzip;.vsi;.wad;.war;.wot;.xef;.xez;.xmcdz;.xpi;.xx;.xz;.yz;.z;.z01;.z02;.z03;.z04;.zap;.zfsendtotarget;.zi;.zipx;.zix;.zl;.zoo;.zpi;.zz;.exe;.lxo;.img;.apk;.sit;.wim;.sdi;.cat;.bat;.vhdx;.swm;.vhd`

**Bookmarks :: Bookmarks** (1 extensions):

`.bookmarks`

### 5.4 Priority / ordering semantics and the UI category model

- Membership vs. order: FileFilter.xml = the COMPLETE membership set (8 categories); `config/PriorityDisplayType.xml` = the priority-tier presentation order — 5 categories (Picture, Video, Document, Audio, Archive), 35 extensions, each `<ext alias="NNxxx">` carries a 2-digit sort key ordering extensions WITHIN a category (00jpg, 01png, 02jpeg...). Full alias table reproduced from `filtering-priority--config-layer.md` §2: Picture: jpg, png, jpeg, gif, tif, eps, psd, bmp, ico; Video: mp4, mov, avi, swf, m4v, fla, wmv; Document: doc, docx, pdf, xls, xlsx, ppt, pptx; Audio: mp3, wav, wma, m4a, ape, flac, aac; Archive: zip, rar, 7z, tar, gzip.
- UI derivation (doc-only claims): consumer is DRWUI — classification pass `CSetClassifyThread` walks FileFilter.xml to tag every result node (`architecture/05-scan-engine-architecture.md` §7 step 5-6: "Classification pass (CSetClassifyThread): FileFilter.xml — 8 top categories"); the Filter dropdown is `CAdvanceFileFilterMgr` and the Type view is the `CClassify*` tree controllers (`config-data-reference.md` §FileFilter; `filtering-priority--config-layer.md` §6: CLeftTreeView/CClassifyLeftTreeView rendering).
- Full pipeline (filtering-priority doc §6): results → FilterFolder.ini noise suppression → FileFilter.xml membership → PriorityDisplayType.xml order → SumaryFileType family grouping → RawConfig.ini carve scope → usefullostfiles.xml emphasis.

## 6. FilterFolder.ini — junk filtering from results

Path: `og-codebase/config/FilterFolder.ini` (BUILDPE copy identical, same md5). Single `[Filter]` section; the matching rule is name equality against a `;`-separated list. Verbatim content:

```ini
[Filter]
FolderName=;Config.Msi;$Windows.~BT;$Windows.~WS;$Windows.~TMP;
FileName=;desktop.ini;._.DS_Store;.DS_Store;$UsnJrnl;IndexerVolumeGuid;WPSettings.dat;MountPointManagerRemoteDatabase;
FatFilterName=;New Folder;新建文件夹;新建資料夾;新しいフォルダー;새 폴더;Neuer Ordner;Nova pasta;Nuova cartella;Nueva carpeta;Nouveau dossier;System Volume Information;AadRecoveryPasswordDelete;ClientRecoveryPasswordRotation;FveDecryptedVolumeFolder;
TxtViewFiles=.TXT;.CFG;.CONFIG;.CSS;.CSV;.HTML;.INF;.INFO;.INI;.JS;.LOG;.XML;.aae;.database_uuid;.srt;.bat;.md;.json;.1ST;.A;.A8S;.ANS;.ARENA;.AS;.ASA;.ASM;.ATH;.ATT;.AVS;.BBZ;.BCS;.BMK;.BOOK;.BPW;.BSD;.BSDL;.BSH;.CAMP;.CEL;.CELX;.CFG;.CFG;.CGI;.CHART;.CMD;.CONF;.CS;.CSH;.CU;.CUS;.DBA;.DIF;.FOUNTAIN;.GM;.GSC;.GSD;.HAML;.HPS;.HTM;.JAV;.JAVA;.JRTF;.M;.M;.MAP;.MARKDOWN;.MCMETA;.MDBACKUP;.MDINFO;.MDL;.MDOWN;.ML;.MXML;.OSU;.OUT;.P6;.PAS;.PHP;.PL;.PNPROJ;.PNPT;.PROPERTIES;.PROPERTIES;.PY;.QC;.QC;.RTX;.S;.SRC;.URL;.WTX;.XQL;.XQY;.XSD;.XSL;.bak;.msbak;
SumaryFileType=aiff_aif;m4p_m4a_m4v_mp4;html_htm;rm_rmvb;mpg_mpeg_mov;mkv_webm;asf_wma_wmv;jpg_jpeg;tif_tiff;ai_pdf;zip_docx_pptx_xlsx;
```

Decoded rules (all from `filtering-priority--config-layer.md` §3, cross-checked against the file above):

1. `FolderName` — folders never shown: Windows upgrade/setup scaffolding (`Config.Msi`, `$Windows.~BT`, `$Windows.~WS`, `$Windows.~TMP`).
2. `FileName` — files hidden: filesystem metadata noise (desktop.ini, ._.DS_Store, .DS_Store, $UsnJrnl, IndexerVolumeGuid, WPSettings.dat, MountPointManagerRemoteDatabase).
3. `FatFilterName` — the localized "New Folder" heuristic: default-named folders in 10 locales (New Folder / 新建文件夹 / 新建資料夾 / 新しいフォルダー / 새 폴더 / Neuer Ordner / Nova pasta / Nuova cartella / Nueva carpeta / Nouveau dossier) plus `System Volume Information` and BitLocker recovery-password artifacts (AadRecoveryPasswordDelete, ClientRecoveryPasswordRotation, FveDecryptedVolumeFolder — Azure AD + FVE state).
4. `TxtViewFiles` — whitelist of extensions the preview panel renders as text (119 case-mixed text-family extensions, verbatim above).
5. `SumaryFileType` — extension unification groups for the summary/counts view: aiff_aif; m4p_m4a_m4v_mp4; html_htm; rm_rmvb; mpg_mpeg_mov; mkv_webm; asf_wma_wmv; jpg_jpeg; tif_tiff; ai_pdf; zip_docx_pptx_xlsx (the "office-in-zip" family — all four are ZIP containers; grouping follows container identity).

Consumer: DRWUI result tree builder (hide OS junk from results) — `config-data-reference.md` §FilterFolder.

## 7. EUUserData — format, content model, and the REAL consumer (erratum #9)

### 7.1 Format and content model

Path: `og-codebase/EUUserData` (install root; BUILDPE copy identical). JSON text, 16891 bytes, md5 `bcc1724be0f8184fe8063d3398dba04d`. 111 per-extension entries, 190 signs total, uniform shape `{ext: {"signs": ["offset,HEX" ...], "mime": "..."}}` — libmagic-style magic + MIME pairs; offsets observed: 0, 2, 4, 8, 30, 60, 84, 257, 512, 526 (NO confidence field, NO min/max — unlike raw_signs.json). Same `offset,hex` grammar as raw_signs.json but with sharper signatures for popular formats (e.g. mxf gets the full SMPTE KLVP key + a `<CTransTimeline>` XML fallback; doc carries 5 magics including the OLE GUID and Word6 `512,ECA5C100`).

### 7.2 The actual consumer — CORRECTIONS.md erratum #9 (SUPERSEDES the doc claims)

**EUUserData never reaches the RAW carving engine.** Mechanically re-verified this session: `grep -c EUUserData` over the full 80,614-line `RAWSearchDLL_decompiled.c` = **0 references**.

Erratum #9 (first-hand both-direction decode, Agent 2 scan-engine session 2026-10-28):

- Sole consumer: **DRWUI's `CHKRepairFileSign`** (RTTI `.?AVCHKRepairFileSign@@` / `.?AVCHKRepair@@` / `.?AVICHKRepairObject@@` / `.?AVCHKRepairAdapterMgr@@`) — read at `%s/EUUserData` (DRWUI :1005387), parsed (:1005497+, "signs" :1005818), consulted by the MatchedFile/NotMatchedFile file-signature checker (:721520-721680) for the CHK repair chain.
- `GetRawUserInfoMap` (the RAWSearchDLL export) is the per-scan **carve-statistics map**: insert-or-increment from the ~70 analyser detection paths (FUN_18000ed00 :11376-11525), cleared at every searcher init (FUN_18000beb0 :9044-9051), read one-way post-scan by DRWUI's "Trigger_Raw"/"FileSystem" report builder (:227538-:227625) — scan OUTPUT, never scan input.

Superseded doc claims (do NOT rely on them): `rawsearch-carving--deep-dive.md` §3 layer 2 ("EUUserData magic/MIME DB — secondary typing") and `config-data-reference.md` ("Consumer: file-type identification for preview + repair routing" — the repair-routing half survives, the RAW-typing half does not) and `userdata-remoteconfig--signature-and-flags.md` §1 ("user-extensible carving"). `architecture/05-scan-engine-architecture.md` :108 ("EUUserData gives MIME/magic typing" in the classification pass) is likewise superseded for the carving pipeline.

### 7.3 FULL 111-entry EUUserData table (verbatim)

| # | ext | signs (offset,HEX) | mime |
|---:|---|---|---|
| 1 | 123 | 0,00001A00051004 | application/vnd.lotus-1-2-3 |
| 2 | cpl | 0,DCDC | application/cpl+xml |
| 3 | epub | 0,504B03040A000200 | application/epub+zip |
| 4 | ttf | 0,0001000000 | application/font-sfnt |
| 5 | gz | 0,1F8B08 | application/gzip |
| 6 | hqx | 0,28546869732066696C65206D75737420626520636F6E76657274656420776974682042696E48657820 | application/mac-binhex40 |
| 7 | doc | 0,0D444F43; 0,CF11E0A1B11AE100; 0,D0CF11E0A1B11AE1; 0,DBA52D00; 512,ECA5C100 | application/msword |
| 8 | mxf | 0,060E2B34020501010D0102010102; 0,3C435472616E7354696D656C696E653E | application/mxf |
| 9 | lha | 2,2D6C68 | application/octet-stream |
| 10 | exe | 0,4D5A | application/octet-stream |
| 11 | class | 0,CAFEBABE | application/octet-stream |
| 12 | dll | 0,4D5A | application/octet-stream |
| 13 | img | 0,000100005374616E64617264204A6574204442; 0,504943540008; 0,514649FB; 0,53434D49; 0,7E742C015070024D52010000000800000001000031000000310000004301FF0001000800010000007e742c01; 0,EB3C902A | application/octet-stream |
| 14 | iso | 0,4344303031 | application/octet-stream |
| 15 | pdf | 0,25504446 | application/pdf |
| 16 | p10 | 0,64000000 | application/pkcs10 |
| 17 | pls | 0,5B706C61796C6973745D | application/pls+xml |
| 18 | eps | 0,252150532D41646F62652D332E3020455053462D332030; 0,C5D0D3C6 | application/postscript |
| 19 | rtf | 0,7B5C72746631 | application/rtf |
| 20 | msf | 0,2F2F203C212D2D203C6D64623A6D6F726B3A7A | application/vnd.epson.msf |
| 21 | fm | 0,3C4D616B657246696C6520 | application/vnd.framemaker |
| 22 | tpl | 0,0020AF30; 0,6D7346696C7465724C697374 | application/vnd.groove-tool-template |
| 23 | wk4 | 0,00001A000210040000000000 | application/vnd.lotus-1-2-3 |
| 24 | wk3 | 0,00001A000010040000000000 | application/vnd.lotus-1-2-3 |
| 25 | wk1 | 0,0000020006040600080000000000 | application/vnd.lotus-1-2-3 |
| 26 | nsf | 0,1A0000040000; 0,4E45534D1A01 | application/vnd.lotus-notes |
| 27 | ntf | 0,1A0000; 0,30314F52444E414E43452053555256455920202020202020; 0,4E49544630 | application/vnd.lotus-notes |
| 28 | org | 0,414F4C564D313030 | application/vnd.lotus-organizer |
| 29 | lwp | 0,576F726450726F | application/vnd.lotus-wordpro |
| 30 | sam | 0,5B50686F6E655D | application/vnd.lotus-wordpro |
| 31 | xul | 0,3C3F786D6C2076657273696F6E3D22312E30223F3E | application/vnd.mozilla.xul+xml |
| 32 | asf | 0,3026B2758E66CF11A6D900AA0062CE6C | asf |
| 33 | cab | 0,49536328; 0,4D534346 | application/vnd.ms-cab-compressed |
| 34 | xls | 512,0908100000060500; 0,D0CF11E0A1B11AE1; 512,FDFFFFFF20000000 | application/vnd.ms-excel |
| 35 | chm | 0,49545346 | application/vnd.ms-htmlhelp |
| 36 | ppt | 512,006E1EF0; 512,0F00E803; 512,A0461DF0; 0,D0CF11E0A1B11AE1 | application/vnd.ms-powerpoint |
| 37 | wks | 0,0E574B53; 0,FF000200040405540200 | application/vnd.ms-works |
| 38 | wpl | 84,4D6963726F736F66742057696E646F7773204D6564696120506C61796572202D2D20 | application/vnd.ms-wpl |
| 39 | cif | 2,5B56657273696F6E | application/vnd.multiad.creator.cif |
| 40 | pptx | 0,504B0304 | application/vnd.openxmlformats-officedocument.presentationml.presentation |
| 41 | xlsx | 0,504B0304 | application/vnd.openxmlformats-officedocument.spreadsheetml.sheet |
| 42 | docx | 0,504B0304 | application/vnd.openxmlformats-officedocument.wordprocessingml.document |
| 43 | prc | 0,424F4F4B4D4F4249; 60,74424D504B6E5772 | application/vnd.palm |
| 44 | pdb | 0,4D2D5720506F636B6574204469637469; 0,4D6963726F736F667420432F432B2B20; 0,736D5F; 0,737A657A; 0,ACED0005737200126267626C69747A2E | application/vnd.palm |
| 45 | qxd | 0,00004D4D585052 | application/vnd.Quark.QuarkXPress |
| 46 | rar | 0,526172211A0700; 0,526172211A070100 | application/vnd.rar |
| 47 | mmf | 0,4D4D4D440000 | application/vnd.smaf |
| 48 | cap | 0,52545353; 0,58435000 | application/vnd.tcpdump.pcap |
| 49 | dmp | 0,4D444D5093A7; 0,5041474544553634; 0,5041474544554D50 | application/vnd.tcpdump.pcap |
| 50 | wpd | 0,FF575043 | application/vnd.wordperfect |
| 51 | xar | 0,78617221 | application/vnd.xara |
| 52 | spf | 0,5350464900 | application/vnd.yamaha.smaf-phrase |
| 53 | dtd | 0,0764743264647464 | application/xml-dtd |
| 54 | zip | 0,504B0304; 0,504B030414000100630000000000; 0,504B0708; 30,504B4C495445; 526,504B537058 | application/zip |
| 55 | amr | 0,2321414D52 | audio/AMR |
| 56 | au | 0,2E736E64; 0,646E732E | audio/basic |
| 57 | m4a | 0,00000020667479704D344120; 4,667479704D344120 | audio/mp4 |
| 58 | mp3 | 0,494433 | audio/mpeg |
| 59 | ogg | 0,4F67675300020000000000000000 | audio/ogg |
| 60 | bmp | 0,424D | image/bmp |
| 61 | emf | 0,01000000 | image/emf |
| 62 | fits | 0,53494D504C4520203D202020202020202020202020202020202020202054 | image/fits |
| 63 | gif | 0,474946383961 | image/gif |
| 64 | jp2 | 0,0000000C6A5020200D0A | image/jp2 |
| 65 | jpg | 0,FFD8FFE0; 0,FFD8FFE1; 0,FFD8FFE2; 0,FFD8FFDB; 0,FFD8FFEE | image/jpeg |
| 66 | png | 0,89504E470D0A1A0A | image/png |
| 67 | psd | 0,38425053 | image/vnd.adobe.photoshop |
| 68 | dwg | 0,41433130 | image/vnd.dwg |
| 69 | ico | 0,00000100; 0,00000200 | image/vnd.microsoft.icon |
| 70 | mdi | 0,4550 | image/vnd.ms-modi |
| 71 | hdr | 0,233F52414449414E43450A | image/vnd.radiance |
| 72 | wmf | 0,010009000003; 0,D7CDC69A | image/wmf |
| 73 | eml | 0,46726F6D3A20; 0,52657475726E2D506174683A20; 0,582D | message/rfc822 |
| 74 | art | 0,4A47040E | message/rfc822 |
| 75 | manifest | 0,3C3F786D6C2076657273696F6E3D | text/cache-manifest |
| 76 | log | 0,2A2A2A2020496E7374616C6C6174696F6E205374617274656420 | text/plain |
| 77 | vcf | 0,424547494E3A56434152440D0A | text/vcard |
| 78 | dms | 0,444D5321 | text/vnd.DMClientScript |
| 79 | ts | 0,47 | text/vnd.trolltech.linguist |
| 80 | 3gp | 4,66747970336770 | video/3gpp |
| 81 | mp4 | 0,000000146674797069736F6D; 0,000000186674797033677035; 0,0000001C667479704D534E56012900464D534E566D703432; 4,6674797033677035; 4,667479704D534E56; 4,6674797069736F6D | video/mp4 |
| 82 | m4v | 0,00000018667479706D703432; 0,00000020667479704D345620; 4,667479706D703432 | video/mp4 |
| 83 | mpeg | 0,000001BA; 0,000001b321000100; 0,000001ba21000100; 0,000001b32100716f; 0,000001ba2100716f; 0,000001b344002c48; 0,000001ba44002c48; 0,000001ba21000109; 0,000001ba44000400; 0,000001ba2fffff13; 0,000001ba44000404 | video/mpeg |
| 84 | mov | 0,000000146674797071742020; 4,6674797071742020; 4,6D6F6F76 | video/quicktime |
| 85 | cpt | 0,4350543746494C45; 0,43505446494C45 | application/mac-compactpro |
| 86 | bz2 | 0,425A68 | application/x-bzip2 |
| 87 | vcd | 0,454E5452595643440200000102001858 | application/x-cdlink |
| 88 | csh | 0,6375736800000002000000 | application/x-csh |
| 89 | jar | 0,4A4152435300; 0,504B0304140008000800; 0,5F27A889 | application/x-java-archive |
| 90 | rpm | 0,EDABEEDB | application/x-rpm |
| 91 | swf | 0,435753; 0,465753; 0,5A5753 | application/x-shockwave-flash |
| 92 | sit | 0,5349542100; 0,5374756666497420286329313939372D | application/x-stuffit |
| 93 | tar | 257,7573746172 | application/x-tar |
| 94 | xz | 0,FD377A585A00 | application/x-xz |
| 95 | midi | 0,4D546864 | audio/midi |
| 96 | aiff | 0,464F524D00 | audio/x-aiff |
| 97 | flac | 0,664C614300000022 | audio/x-flac |
| 98 | ram | 0,727473703A2F2F | audio/x-pn-realaudio |
| 99 | rm | 0,2E524D46 | audio/x-pn-realaudio |
| 100 | ra | 0,2E524D460000001200; 0,2E7261FD00 | audio/x-realaudio |
| 101 | pgm | 0,50350A | image/x-portable-graymap |
| 102 | rgb | 0,01DA01010003 | image/x-rgb |
| 103 | flv | 0,464C5601 | video/x-flv |
| 104 | mkv | 0,1A45DFA3 | video/x-matroska |
| 105 | avi | 0,52494646 | video/x-msvideo |
| 106 | x3f | 0,464F5662 | x3f |
| 107 | heic | 4,667479706D696631; 4,6674797068656963 | heic |
| 108 | wav | 8,57415645666D74 | wav |
| 109 | mts | 0,47; 4,47 | ts |
| 110 | tif | 0,4D4D002A; 0,49492A00; 0,49495500; 0,4949524F; 0,494A5546; 0,46554A49; 0,4D4D4F52 | tiff |
| 111 | cr3 | 4,66747970637278 | cr3 |

## 8. Signature confidence → user-facing recovery chance (cross-ref only)

- raw_signs.json carries per-sign confidence (0.50-1.00); the engine combines header + tail + size-gate confidence to rank overlapping carve candidates (§1.3). That ranking is internal to carving overlap resolution.
- The user-facing recovery-chance/grading model is a DRWUI subsystem and is agent F's scope; the corpus anchor is `re-workspace/artifacts/DRWUI-subsystems--assistant-grading-preview.md` (cross-linked from `analyser-granular-batch1--pst-rar-mkv-heic.md` §5 as "Category rollup"), where per-format analyser type-IDs (§2/§3 tables) roll up into the assistant's top-level categories 5=Graphics, 6=Document, 7=Archive, 8=Video, 9=Audio, 0xB=Other. Details not extracted here by design.

## 9. UNRESOLVED — corpus does not document

1. **Confidence parse site in the loader**: `FUN_18001e510` visibly consumes only fields 0 (offset) and 1 (hex) of each `off,hex,conf` sign string; the code that parses the confidence float / applies it at scan time is not pinned to a function in the decompile reads or docs. The docs' claim (header+tail+confidence combination ranking) stands, but the exact consumer function is UNRESOLVED.
2. **Scan-time consumer of the parsed raw_signs maps**: which function walks the four maps built by `FUN_18001ea40` during carving is not documented; dispatch order (u16 → u32 4CC → JSON) is [INFERRED] in `raw-dual-registry--u16-magic-keys.md` §1, not [CODE].
3. **DAT_18006b014 separator string**: used as the split separator at :23613; byte content not in the decompile dump (the "," reading is inferred from the `off,hex,conf` grammar + the retdec key confirmations).
4. **`architecture/05-scan-engine-architecture.md` :106-108 parenthetical** ("Archive 59, Folders" alongside "1,489 extensions") does not match the actual FileFilter.xml census (Archive 219 elements, no Folders category); the doc-only parenthetical is UNRESOLVED against the file. The erratum-#5-reconciled counts in §5.2 are the ground truth.
5. **AIFF/"ID" and 0x0100/0x0000 u16-key decodings** are [INFERRED-partial] in `raw-dual-registry--u16-magic-keys.md` §6; the "70 unique keys" table's chains marked "—" (census §3) are not attributed.
6. **tinyxml2 vs. istream reader**: the deep-dive correction (istream tokenizer for raw_signs.json) is followed here and verified first-hand for the load path; tinyxml2 classes exist in-binary (census §4, family-special roster) but which OTHER configs they parse is not enumerated.
7. **RawConfig.ini key list** is listed here in full (§5.4 context, file read this session: 34 toggles, STL=0 and VPJ=0 disabled, all others =1); the docs' pre-erratum "37 toggles" reading is superseded by erratum #5 — no further per-key semantics are documented.

---

Sheet generated by `/home/z/my-project/scripts/gen_ref_signatures.py` from the read-only corpus; tables machine-reproduced from:
- `og-codebase/raw_signs.json` (139 entries), `og-codebase/EUUserData` (111), `og-codebase/FileFilter.xml`, `og-codebase/config/FilterFolder.ini`, `og-codebase/config/RawConfig.ini`, `og-codebase/config/PriorityDisplayType.xml`
- Docs: `re-workspace/artifacts/CORRECTIONS.md`, `SearchDLL/rawsearch-carving--deep-dive.md`, `SearchDLL/raw-dual-registry--u16-magic-keys.md`, `SearchDLL/rawsearchdll--analyser-registry-census.md`, `SearchDLL/rawsearchdll--family-{brance,bruteforce,filegen,rawspeed,special,xjq}.md`, `SearchDLL/rawsearchdll--zip-analyser-carving.md`, `SearchDLL/analyser-granular-batch1--pst-rar-mkv-heic.md`, `config-files/{userdata-remoteconfig--signature-and-flags,config-data-reference,filtering-priority--config-layer}.md`, `architecture/05-scan-engine-architecture.md`
- Decompiled: `re-workspace/reversed/ghidra-searchdll/RAWSearchDLL_decompiled.c` (primary), `re-workspace/reversed/ci-multitool/searchdll/RAWSearchDLL/retdec_decompiled.c` (secondary string confirmation)
