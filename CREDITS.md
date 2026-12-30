# Musicus Stem Separator · Component credits

This build includes parts licensed for **noncommercial use**. It runs locally. It does not grant rights to other people's audio or to a commercial release.

## DeFormer-M

Copyright © Meta Platforms, Inc. and affiliates. Or Tal and Yossi Adi, *DeFormer — Latent-Based Music Source Separation Beyond Four Stems*. [Research paper](https://arxiv.org/abs/2612.27220) · [Upstream code](https://github.com/facebookresearch/DeFormer/tree/479901744958475bca09d0c1e52ae088752fb056) · [Model card](https://huggingface.co/facebook/DeFormer) · [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/)

The checkpoint is excluded from source and binary packages. Users may obtain the [unchanged file](https://huggingface.co/facebook/DeFormer/tree/5e8783ca563f997dc697bc10c0241a1e42d63ee7) directly from Hugging Face. Musicus adapts the reference implementation to Rust. Changes include a fixed tensor index, sample transforms, blockwise CPU inference, Metal and DirectML acceleration, parallel Windows decoding, overlapping windows, cancellation, transport and export. The DeFormer-derived files in `src/deformer/`, the separate `musicus-deformer` executable and the checkpoint remain under CC BY-NC 4.0. See LICENSE-DeFormer.txt. Retain attribution and the notice of changes if sharing. No endorsement by the original authors is implied.

## HT-Demucs

Copyright © Meta Platforms, Inc. and affiliates. Simon Rouard, Francisco Massa and Alexandre Défossez, *Hybrid Transformers for Music Source Separation*, ICASSP 2023. [Demucs source and MIT license](https://github.com/facebookresearch/demucs) · [Four-stem model](https://huggingface.co/StemSplitio/htdemucs-onnx) · [Six-stem model](https://huggingface.co/StemSplitio/htdemucs-6s-onnx)

ONNX export and model packaging by StemSplit, released under MIT. The original fp16-weight files are unchanged. The Windows GPU package also includes six graph partitions derived from them. Musicus supplies local session setup, stem ordering, overlap weights and buffering. See LICENSE-Demucs.txt.

## Audio to MIDI

Dettato, copyright 2026 KobiMusic. [Code, version 2.0.1](https://github.com/kobimusic/dettato/tree/097b0bd3061ff367e36d4f9a1b9970aa0a62ae1a), [transcriber](https://huggingface.co/kobimusic/dettato/tree/a0d1e354d282c4ed458b83b287065587979b053e), [drums](https://huggingface.co/kobimusic/dettato-drums/tree/97801f2328e32e4c87b12586aa81121f62cacacb) and [evidence repairer](https://huggingface.co/kobimusic/dettato-evidence/tree/5633f28ee330a48bc31bdd3f9f98bb1a71206141) are distributed under Apache 2.0. Preserve LICENSE-Dettato.txt and NOTICE-Dettato.txt.

Changes for Musicus include ONNX conversion and packaging, Rust feature extraction, tuning, note decoding and evidence handling, bounded windows, one combined drum model with kit and orchestral routing, velocity estimates, per-stem assignment in place of automatic grouping, and an optional bass filter. Musicus estimates tempo and key separately and writes a synchronised MIDI file. These adaptations have their own validation results. Benchmark figures for upstream Dettato cannot be applied directly to them.

## Preview instruments

The Stem Separator MIDI preview bank (`assets/preview.pcm`) contains 147 edited recordings under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The bank uses level and tuning adjustments, trimming, filtering and 32 kHz mono PCM. The individual paths, revisions, pitches and recording credits are listed in samples.json. The bundled notices are CC0-meta.txt, CC0-drums.txt and CC0-vsco.txt.

* 72 piano, bass and guitar recordings from [Meta Open Sound](https://github.com/facebookincubator/Meta-open-sound/tree/a35af6ccc89efbb119778d41d12db03ecafb3889).
* 24 recordings from [Virtuosity Drums](https://github.com/sfzinstruments/virtuosity_drums/tree/9f04cf9a734527edfbb0a4eee1f674e45bbf71bc) by Versilian Studios and Karoryfer.
* 51 recordings from [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE/tree/440300901dfe9275fd84e0b7763af1f8443ae62e) by Versilian Studios.

## Runtime, codecs and fonts

* The Windows GPU package adds Microsoft ONNX Runtime DirectML 1.22.0 and Microsoft.AI.DirectML 1.15.4. See the ort and dml notices under Licenses.
* Microsoft ONNX Runtime under MIT. The macOS package uses Microsoft's [1.22.0 arm64 release](https://github.com/microsoft/onnxruntime/releases/tag/v1.22.0). The Windows package uses the [x64 static CRT build of 1.28.2](https://github.com/csukuangfj/onnxruntime-libs/releases/tag/v1.28.2) selected by [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/blob/master/cmake/onnxruntime-win-x64.cmake). See the platform-specific ONNX notices and commit identifier. Telemetry is disabled.
* [Symphonia 0.5.5](https://github.com/pdeljanov/Symphonia) under MPL 2.0. Musicus preserves Matroska DiscardPadding for Opus. MPL-Sources.zip contains the covered source including the change. LICENSE-MPL.txt applies to those files.
* [Opus](https://opus-codec.org/) by Xiph.Org and contributors, integrated using opusic-sys. See Rust-Notices.txt for its BSD license, other Rust dependencies and font notices. Lato by Łukasz Dziedzic under the SIL Open Font License, see OFL.txt.
* Musicus exports a project based on its own audio session. GarageBand and Logic Pro are Apple trademarks. The .band format is proprietary. DAWproject is the open [exchange format](https://github.com/bitwig/dawproject) used by several DAWs. These products are not included.

## Sharing the code

Copyright © 2026 Christian Schrinner. Original Musicus Stem Separator code and documentation are available under the [MIT License](LICENSE). Include the copyright and permission notices with copies or substantial portions.

This repository and the full binary packages have multiple licenses. The MIT grant does not cover third-party material. Preserve the notices above, including Apache attribution and the MPL source obligations. The DeFormer implementation is compiled into a separate worker. Its noncommercial terms apply even when the checkpoint is absent. For a distribution without that component, omit the helper, its derived sources and index, and any checkpoint. Review all remaining asset and dependency terms for your intended use. License files are under `assets/` in source and `Licenses/` in packages.
