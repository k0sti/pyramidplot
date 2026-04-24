bridge:
    cargo run -p fips-bridge --release -- -a '[::]:8088'

demo:
    miniserve demo --port 8888 --interfaces ::
