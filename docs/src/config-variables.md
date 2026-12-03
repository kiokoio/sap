# Config Variables

We can pass in the ability to get config variables with the following code:

```rust
use saps::config::GetConfigVariable;
use saps::errors::saps::SapsError;


pub fn check_var<C: GetConfigVariable>() -> Result<String, SapsError> {
    C::get_config_variable("NAME")
}


#[cfg(test)]
mod tests {

    use super::*;
    use saps::define_static_config;

    // define a static struct for config that maps keys on the left
    // to values on the right for testing
    define_static_config!(
        TestConfig,
        "NAME" => "maxwell"
    );

    #[test]
    fn test_check_var() {
        let outcome: String = check_var::<TestConfig>().expect("variable is present");
        assert_eq!(outcome, "maxwell");
    }
}
```

You can mount the config var struct just like you would mounting a DB handle to the server with a factory function. For ease you can use the `use saps::config::EnvConfig;` but this will check config variables for every lookup which is not optimal and surprisingly slow when there's contention. You can use the `define_env_config` macro for optimal config lookups with the following code:

```rust
use saps::define_env_config;
use saps::errors::saps::SapsError;

define_env_config!(LiveConfig, "DB_CONNECTION", "SECRET_KEY", "RATE_LIMIT");

fn main() {
    let result: Result<(), SapsError> = LiveConfig::init();
}
```

What happens here essentially is that the `LiveConfig::init()` loops through all the keys provided and gets them from the environment variables. This means you will fail fast if an environment variable is missing. The macro creates oncelocks for each key and a match statement returning the specific oncelock variable depending on the key passed in. This gives us lock free reads that are faster than a hashmap until the number of keys gets into the 100s. Then it is advised that you should look into hashmaps. Once the `init` is called, the config cannot be altered, or reset for the duration of the program.

It must be noted that every lookup clones the value at this point in time. This isn't too bad for now but will work on removing this.
