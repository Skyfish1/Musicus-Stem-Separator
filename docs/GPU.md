# Musicus Windows GPU build with optimized DeFormer-M

Open **Musicus Stem Separator.exe** directly. The device button in the lower left selects GPU or CPU for stem separation. The adjacent Eco / Boost control selects one or up to four CPU threads. A GPU job still uses the CPU for some operations. MIDI uses CPU.

This unsigned build starts with GPU and Boost when the complete runtime is present and the single NVIDIA device reported by Windows nvidia-smi is a GeForce RTX 5070 Ti with at least 5120 MiB free at launch. The device profile is based on local measurements. Other or unrecognized configurations start on CPU. You can toggle the device for this session. A manual GPU selection overrides the startup preference. There is no continuous memory monitor or automatic rerun after an error. If separation fails, switch to CPU and retry.

For the measured DeFormer speedup, select **GPU** and **Boost**. The worker uses up to four CPU lanes for independent encoder rows and decoder slots. GPU utilization still varies throughout each window.

Keep the six ONNX files beside the EXE with the DirectML directory and helper. The separate noncommercial DeFormer checkpoint must be installed on each PC. The two Test scripts remain available for per-recording comparisons. They only enable passed modes for their optional test launch.

See the Windows GPU benchmarks in QA.md in the docs folder for timings and limitations.
