# KakaoTalk Linux Launcher notices

Unofficial compatibility launcher. Kakao does not sponsor this project.
KakaoTalk identifies the Windows product. No Kakao client, installer, icon,
account data, proprietary emoji artwork or user profile is distributed.

## Launcher

The original Rust launcher, native helpers, scripts, documentation and
project icon are covered by the MIT License. Third-party components below
retain their own terms. The package includes source and build instructions
under /usr/share/kakaotalk-linux-launcher/source.

MIT License

Copyright (c) 2026 KakaoTalk Linux Launcher contributors

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.

## Wine

Wine patch files are LGPL-2.1-or-later. Changes dated 2026-12-20 include
popup transparency (0014), return focus (0017) and matching the visible
bounds and pixel formats of tray icons (0018). The latter uses a local
image only when supplied separately. See tools/build_wine.sh for variants.

On 2026-12-20 the experimental X11 driver was changed to select ARGB windows, keep direct GL presentation and scope swap scheduling to selected Qt popups. See patch 0015. A separate experimental build tags two matching Qt button menus with the X11 dropdown menu type under patch 0016.

The modified wineserver, Linux win32u.so and winex11.so modules and x64
imm32.dll and dwrite.dll of Wine 12.0-rc2 are distributed under the
GNU Lesser General Public License version 2.1 or later. See Wine.txt,
Wine-Authors.txt and Wine-LGPL-2.1.txt. The launcher extracts these files.
Wine starts the server as a separate process and loads the modules at runtime. The source directory
in the package includes the matching Wine source, dated changes, checksums
and a rebuild script. The local source bundle also supplies the Rust source
and link instructions for rebuilding with replacement modules. The full
unmodified upstream runtime is obtained separately from WineHQ.

## Pudding Symbols and optional KTN Symbols

Copyright 2013 Google LLC. This separate text font uses 336 outlines from
[Noto Emoji 3.002](https://github.com/google/fonts/tree/main/ofl/notoemoji).
The default weight was subset, rescaled, renamed and given a VS15 map.
Each font is distributed under the SIL Open Font License 1.1.
See NotoEmoji-OFL.txt. The optional version uses tools/build_symbols.py.

## Milk Pudding

Copyright (c) 2026 Milk Pudding artwork creators. All rights reserved in
the 55 original drawings listed in docs/BUILD.md, subject to the grant below.
The launcher MIT license does not cover those drawings.

Permission is granted to install, use and display the original drawings
as part of the bundled MilkPuddingCompat.ttf font in this launcher, and to
copy and redistribute the unmodified font with the launcher, including
source distributions and rebuilt packages, with this notice. Original
drawing sources are not distributed. This grant does not limit any rights
in third-party material under its own licenses.

The default compatibility font uses those 55 designs and 3,908 fallback
sequences. Gradients are approximated in COLR v0. The Twemoji notices below
apply to the fallback artwork.

## Optional KTN Color and shared credits

Both color fonts use modified Twemoji artwork under CC BY 4.0. The source
of the independently drawn supplemental shapes in tools/supplement.py
is under MIT. Their rendered glyphs are also offered under CC BY 4.0.
These cover 19 fully qualified Unicode 18 sequences in the optional build.

Standalone VS16 digits, # and * use recolored foreground layers from the
Twemoji keycaps. U+20E3 receives a separate rounded stroke for split runs.

- [Twemoji Mozilla 0.7.0](https://github.com/mozilla/twemoji-colr/releases/tag/v0.7.0)
  from the Mozilla Foundation (2016–2018), code under Apache 2.0.
  [Twemoji](https://github.com/twitter/twemoji) graphics by Twitter and other
  contributors under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
  See Twemoji.md, Apache-2.0.txt and CC-BY-4.0.txt.
- [Twemoji 17.0.3](https://github.com/jdecked/twemoji/releases/tag/v17.0.3)
  artwork by Twitter (2014–2021), Jason Sofonia, Justine De Caires
  (2022–present) and other contributors, also under CC BY 4.0.
- Changes in December 2026 include a new family name, composite monochrome
  outlines, additional GSUB rules, supplementary shapes, palette changes, merging
  317 additional Twemoji SVGs (320 in the optional build) as COLR layers, and a dedicated text heart face.
  No upstream endorsement is implied. Rights in the CC BY content remain
  available under that license. The optional build uses tools/build_compat.py.
- The Unicode standard test corpus is a separate development input. The
  distribution does not include the upstream data file. NanumGothic and
  system fallback fonts are obtained via Ubuntu dependencies, not embedded.

## Compiler, runtime and libraries

The locked Rust dependencies and their notices are recorded in
Rust-dependencies.txt including Unicode-3.0 for unicode-ident.
See rust-stdlib.txt, mingw-w64.txt and gcc-mingw.txt for toolchain notices.
Windows Qt, PySide, Python and offline test executables are not packaged.

