# PyramidPlot

Real-time signal and time-series data visualizer/plotter with efficient data storage. Aims for clean but information-rich single-view visualilzation. Especially log-time view allows full history plot but still maintaining high resolution and real-time view for new/incoming data.
Planned with shared code for server and client (rust+WASM), but currently is just a standalone web app, in `demo/index.html`.
FIPS mesh size plot requires existing FIPS node and active bridge server (start with `just bridge`).
