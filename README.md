# cdcantrip-types

The message types that the server and the drive agent of cdcantrip, a CD ripper, exchange over their control channel (JSON in WebSocket text frames), and the AccurateRip calculations that both sides need.

The crate holds types and pure functions only: no I/O, async runtime or framework. While the version is 0.x, any release may break compatibility. It is not published on crates.io.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
