# Local change to Symphonia 0.5.5

Source from [symphonia-format-mkv 0.5.5](https://crates.io/crates/symphonia-format-mkv/0.5.5), released under [MPL 2.0](https://www.mozilla.org/MPL/2.0/).

Musicus preserves Matroska DiscardPadding in BlockGroupElement and Frame. The demuxer converts that field into packet trimming for Opus at 48 kHz. This affects src/segment.rs, src/lacing.rs and src/demuxer.rs. The modified files remain under MPL 2.0. A copy of this source is included with the application.
