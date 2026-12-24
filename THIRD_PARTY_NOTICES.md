# Third-party notices

Islera contains code adapted from the projects below and links the libraries
in the table. No GPL or AGPL code is used.

## PixelPerch

<https://github.com/Rover1218/PixelPerch>, commit `381c065de381e8d59f2e541142ecf1f2f8b2ea22`.
Which files were adapted, and how, is listed in [COMPONENT_MAP.md](COMPONENT_MAP.md).

```text
MIT License

Copyright (c) 2026 Rover1218

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## liquid-glass-studio

<https://github.com/iyinchao/liquid-glass-studio>, commit `33a9ae2b2dda797835da67d45e4b2785b0c586aa`.
The optics of Liquid Glass in `crates/renderer/src/lens.rs` are adapted from its shader.

```text
MIT License

Copyright (c) 2024 Charles Yin

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Muelle

<https://github.com/crafter-station/Muelle>, commit `8d355a1876abb7be3cd6026fcfdf3af5ec22952a`.
The messages and rules of progress on a taskbar button in `crates/core/src/band.rs` are adapted from its `crates/muelle-shell/src/taskband.rs`.

```text
MIT License

Copyright (c) 2026 Muelle contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Libraries inside the exe

| Crate | Version | Licence | Copyright |
|---|---|---|---|
| itoa | 1.0.19 | MIT OR Apache-2.0 | see the crate |
| memchr | 2.8.4 | Unlicense OR MIT | Copyright (c) 2015 Andrew Gallant |
| serde | 1.0.230 | MIT OR Apache-2.0 | see the crate |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | see the crate |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | see the crate |
| windows | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-collections | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-core | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-future | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-link | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-numerics | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-reference | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-result | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-strings | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-threading | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| windows-time | 0.101.0 | MIT OR Apache-2.0 | Copyright (c) Microsoft Corporation. |
| zmij | 1.0.23 | MIT | see the crate |

`memchr` is used under MIT, the crates offered as "MIT OR Apache-2.0" under MIT:

```text
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Used for pictures and tests only, not part of the exe

`tiny-skia` (BSD-3-Clause) and `ab_glyph` (Apache-2.0). The pictures in
`docs/pictures` are set in [Inter](https://rsms.me/inter/) (SIL Open Font
License 1.1); the app itself uses the fonts of Windows.

## Logos of AI services

`assets/logos/` holds the logos of Claude, ChatGPT, Gemini, Grok, Perplexity
and Kimi, set on a square tile. They are trademarks of Anthropic, OpenAI,
Google, xAI, Perplexity AI and Moonshot AI. Islera shows each only on the
button that opens that service's own page, to say which page it is; this
implies no endorsement or partnership.

- Claude, ChatGPT, Perplexity and Kimi: made from the files in the owners' own
  press and brand kits; Gemini from the icon in Google's Workspace branding
  package.
- Grok: xAI's brand page offers no file of it, so it is made from the SVG of
  `@lobehub/icons-static-svg` 1.107.0 (MIT, © LobeHub), which draws the mark.

## Development previews

The development changes add no third-party runtime libraries. The local PNG preview run used Segoe UI from Windows. Font files are not distributed with the source or the gallery.
