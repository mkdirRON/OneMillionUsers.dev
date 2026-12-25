# Arena

*(Working name.)*

A competition where players get a production scenario, build a system for it, and see how long it survives. Each entry runs on three small simulated servers, goes through growing load and server failures, and is ranked on scale, latency, reliability and fault tolerance.

See the [version 1 design](docs/design.md) and the [diagrams](https://claude.ai/artifact/DbPXhR5SM4p9NJymPz9rTK).

## Where things stand

The first piece is the simulator, as a command-line tool that runs on your own machine.

## Commands

```
cargo test                          # run the tests
cargo run -- http://localhost:8080  # time one request
cargo run --example demo_server     # start a server to practise on
```
