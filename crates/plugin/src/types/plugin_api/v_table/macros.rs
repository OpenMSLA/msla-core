#[macro_export]
macro_rules! __plugin_method {
    ($plugin_type:ty, $method:ident($($arg:ident: $arg_type:ty),*) $(-> $ret:ty)?) => {
        {
            unsafe extern "C" fn $method(
                ptr: *mut std::ffi::c_void,
                $($arg: $arg_type),*
            ) $(-> $ret)? {
                unsafe { &mut *(ptr as *mut $plugin_type) }.$method($($arg),*)
            }
            $method
        }
    };
}

#[macro_export]
macro_rules! __plugin_feature {
    ($plugin_type:ty, greet) => {{
        static F: $crate::types::plugin_api::v_table::PluginGreetFeature =
            $crate::types::plugin_api::v_table::PluginGreetFeature {
            print_greet: $crate::__plugin_method!($plugin_type, print_greet(name: ABIString)),
            };

        &F as *const _
    }};

    ($plugin_type:ty, $feature:ident) => {
        compile_error!(concat!("Unknown plugin feature: ", stringify!($feature)));
    };
}

#[macro_export]
// Exports plugin symbols via v table from dll
macro_rules! export_plugin {
    ($plugin_type:ty, features: [$($feature:ident),* $(,)?]) => {
        use std::ffi::c_void;

        unsafe extern "C" fn __plugin_destroy(ptr: *mut std::ffi::c_void) {
            if !ptr.is_null() {
                let _ = unsafe { Box::from_raw(ptr as *mut $plugin_type) };
            }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn create_plugin()
        -> $crate::types::plugin_api::v_table::PluginVTable {
            let instance = Box::into_raw(Box::new(<$plugin_type>::default()));

            $crate::types::plugin_api::v_table::PluginVTable {
                instance: instance as *mut std::ffi::c_void,
                lifecycle: $crate::types::plugin_api::v_table::PluginLifecycle {
                    on_load: $crate::__plugin_method!($plugin_type, on_load()),
                    on_unload: $crate::__plugin_method!($plugin_type, on_unload()),
                    get_info: $crate::__plugin_method!($plugin_type, get_info() -> PluginInfo),
                    destroy: __plugin_destroy,
                },

                features: $crate::types::plugin_api::v_table::PluginFeatures {
                    $(
                        $feature: $crate::__plugin_feature!(
                            $plugin_type,
                            $feature
                        ),
                    )*

                    ..Default::default()
                },
            }
        }
    };
}
