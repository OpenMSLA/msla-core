use std::collections::HashMap;

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use quote::{format_ident, quote};
use syn::{
    Attribute,
    DeriveInput,
    Ident,
    Item,
    ItemImpl,
    ItemMod,
    ItemTrait,
    LitByteStr,
    ReceiverKind,
    Result,
    ReturnType,
    TraitItem,
    TraitItemFn,
    parse_macro_input,
    parse_quote,
    spanned::Spanned,
};

fn find_impl_attr(item_impl: &mut ItemImpl) -> Result<Option<Ident>> {
    let attr_idx = item_impl
        .attrs
        .iter()
        .position(|a| a.path().is_ident("plugin_feat"));

    Ok(if let Some(idx) = attr_idx {
        let attr = item_impl.attrs.remove(idx);
        Some(attr.parse_args::<Ident>()?)
    } else {
        None
    })
}

fn strip_plugin_prefix(trait_ident: &Ident) -> Result<Ident> {
    let raw = trait_ident.to_string();
    let name = raw.strip_prefix("r#").unwrap_or(&raw);

    let stripped = name.strip_prefix("Plugin").ok_or_else(|| {
        syn::Error::new(
            trait_ident.span(),
            format!("Expected trait with Plugin prefix `{name}`"),
        )
    })?;

    if stripped.is_empty() {
        return Err(syn::Error::new(trait_ident.span(), "Incorrect trait name"));
    }

    Ok(Ident::new(stripped, trait_ident.span()))
}

fn copy_docs(method: &TraitItemFn) -> Vec<&Attribute> {
    method
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .collect()
}

/// Gets path to the msla_plugin_system
fn get_sdk_path() -> proc_macro2::TokenStream {
    match crate_name("msla-plugin-system") {
        Ok(FoundCrate::Itself) => quote!(crate),
        Ok(FoundCrate::Name(name)) => {
            let ident = syn::Ident::new(&name.replace('-', "_"), proc_macro2::Span::call_site());
            quote!(::#ident)
        },
        Err(_) => panic!("Could not find SDK crate"),
    }
}

#[proc_macro_attribute]
pub fn plugin(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut input = parse_macro_input!(item as ItemMod);
    let sdk = get_sdk_path();
    let Some(content) = &mut input.content else {
        return syn::Error::new(input.span(), "Empty plugin")
            .into_compile_error()
            .into();
    };

    let mut features = HashMap::new();
    let mut main_found = false;
    let mut struct_name: Option<Box<syn::Type>> = None;

    for field in &mut content.1 {
        if let syn::Item::Impl(item_impl) = field {
            let feat_attr: Option<Ident> = match find_impl_attr(item_impl) {
                Ok(feat_attr) => feat_attr,
                Err(error) => return error.into_compile_error().into(),
            };

            if let Some(feat_ident) = feat_attr {
                if feat_ident.eq("main") {
                    main_found = true;
                }
                struct_name = Some(item_impl.self_ty.clone());
                features.insert(feat_ident, item_impl.clone());
            }
        }
    }

    let Some(struct_name) = struct_name else {
        return syn::Error::new(input.span(), "Plugin didn't implement any SDK trait")
            .into_compile_error()
            .into();
    };

    if !main_found {
        return syn::Error::new(
            input.span(),
            "Plugin must implement the PluginLifecycle trait",
        )
        .into_compile_error()
        .into();
    }

    for (feat_name, feat_ident) in &features {
        let Some(trait_) = &feat_ident.trait_ else {
            return syn::Error::new(feat_ident.span(), "Non-trait impl cannot be a feature")
                .into_compile_error()
                .into();
        };
        let trait_name = &trait_.0;
        let m = format_ident!("__FEAT_NAME__{feat_name}");

        content.1.push(parse_quote! {
            const _: () = {
                <#struct_name as #trait_name>::#m;
            };
        });
    }

    let mut wrapper_functions = Vec::new();
    let mut export_functions: Vec<Item> = Vec::new();

    for (feat_name, feature_impl) in &features {
        let mut methods = HashMap::new();
        for impl_item in &feature_impl.items {
            if let syn::ImplItem::Fn(impl_item_fn) = impl_item {
                let base_ident = &impl_item_fn.sig.ident;
                let ident = format_ident!("{base_ident}_{feat_name}_wrapper");
                let mut inputs: Vec<proc_macro2::TokenStream> = Vec::new();
                let mut inputs_body_cast: Vec<proc_macro2::TokenStream> = Vec::new();
                let mut mutable_instance = false;

                for arg in impl_item_fn.sig.inputs.iter() {
                    match arg {
                        // Self branch
                        syn::FnArg::Receiver(rec) => {
                            mutable_instance =
                                matches!(&rec.kind, ReceiverKind::Reference(_, _, Some(_)));
                            inputs.push(if mutable_instance {
                                quote! {ptr: *mut std::ffi::c_void}
                            } else {
                                quote! {ptr: *const std::ffi::c_void}
                            });
                        },
                        // Args
                        syn::FnArg::Typed(pat_type) => {
                            let name = &pat_type.pat;
                            let ty = &pat_type.ty;

                            inputs.push(quote! {#name: <#ty as #sdk::AbiArg>::Wire});
                            inputs_body_cast
                                .push(quote! { unsafe { #sdk::AbiArg::from_wire(#name) } });
                        },
                    }
                }

                let instance_cast = if mutable_instance {
                    quote! {unsafe {&mut *(ptr as *mut #struct_name)}}
                } else {
                    quote! {unsafe {&*(ptr as *const #struct_name)}}
                };

                let ret = quote! { #instance_cast.#base_ident(#(#inputs_body_cast),*) };
                let (return_type, returns): (syn::Type, proc_macro2::TokenStream) =
                    match &impl_item_fn.sig.output {
                        ReturnType::Default => (parse_quote!(()), parse_quote!(#ret)),
                        ReturnType::Type(_, ty) => (
                            parse_quote!(<#ty as #sdk::types::plugin_api::abi_types::abi_arg::AbiReturn>::Wire),
                            parse_quote!(<#ty as #sdk::types::plugin_api::abi_types::abi_arg::AbiReturn>::into_wire(#ret) ),
                        ),
                    };

                wrapper_functions.push(parse_quote! {
                    unsafe extern "C" fn #ident(#(#inputs),*) -> #return_type {
                        #returns
                    }
                });
                methods.insert(base_ident, ident);
            }
        }

        let (trait_name, _) = feature_impl.trait_.as_ref().unwrap();
        let abi_trait_name = format_ident!("{}ABI", trait_name.segments.last().unwrap().ident);
        let fields = methods.iter().map(|(base, ident)| quote! {#base: #ident});

        export_functions.push(parse_quote! {
            #[unsafe(no_mangle)]
            unsafe extern "C" fn #feat_name() -> #sdk::#abi_trait_name {
                #sdk::#abi_trait_name {
                    #(#fields),*
                }
            }
        })
    }

    content.1.extend(wrapper_functions);
    content.1.extend(export_functions);
    content.1.push(parse_quote! {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn create_plugin_v1() -> *mut std::ffi::c_void {
            Box::into_raw(Box::new(#struct_name::new())).cast::<std::ffi::c_void>()
        }
    });
    content.1.push(parse_quote! {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn destroy_plugin_v1(ptr: *mut std::ffi::c_void) {
            if !ptr.is_null() {
                unsafe {
                    drop(Box::from_raw(ptr.cast::<#struct_name>()));
                }
            }
        }
    });

    let features_export: Vec<proc_macro2::TokenStream> = features
        .keys()
        .map(|feat| {
            let symbol_bytes = LitByteStr::new(feat.to_string().as_bytes(), feat.span());
            quote! {
                #sdk::types::plugin_api::abi_types::string::ABIString {
                    ptr: #symbol_bytes.as_ptr(), len: #symbol_bytes.len()
                }
            }
        })
        .collect();

    content.1.push(parse_quote! {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn plugin_features_v1() -> #sdk::types::plugin_api::abi_types::AbiFeatureList {
            const FEATURES: &[#sdk::types::plugin_api::abi_types::string::ABIString] = &[#(#features_export),*];

            #sdk::types::plugin_api::abi_types::AbiFeatureList {
                ptr: FEATURES.as_ptr(),
                len: FEATURES.len(),
            }
        }
    });

    quote::quote!(#input).into()
}

#[proc_macro_attribute]
pub fn plugin_feat(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

#[proc_macro_attribute]
pub fn plugin_feat_internal(attr: TokenStream, item: TokenStream) -> TokenStream {
    let feat_ident = parse_macro_input!(attr as Ident);
    let mut item_trait = parse_macro_input!(item as ItemTrait);
    let sdk = get_sdk_path();

    let mut vtable_methods = Vec::new();
    let mut iface_methods = Vec::new();
    let mut host_iface_methods = Vec::new();
    for child in &item_trait.items {
        if let TraitItem::Fn(f) = child {
            let ident = &f.sig.ident;
            let mut inputs_vtable = Vec::new();
            let mut inputs_iface_impl = Vec::new();
            let mut inputs_iface_impl_args = Vec::new();
            let mut feat_call_args = Vec::new();
            let mut mut_closure_host_call = quote! {};
            let doc = copy_docs(f);

            for input in f.sig.inputs.iter() {
                match input {
                    // Self branch
                    syn::FnArg::Receiver(rec) => {
                        let mutability =
                            matches!(&rec.kind, ReceiverKind::Reference(_, _, Some(_)));
                        let (s, s_iface) = if mutability {
                            mut_closure_host_call = quote! {mut};
                            (quote! {*mut std::ffi::c_void}, quote! {&mut self})
                        } else {
                            (quote! {*const std::ffi::c_void}, quote! {&self})
                        };

                        inputs_vtable.push(s);
                        inputs_iface_impl.push(s_iface);
                    },
                    // Args
                    syn::FnArg::Typed(pat_type) => {
                        let name = &pat_type.pat;
                        let ty = &pat_type.ty;

                        inputs_vtable.push(quote! {#name: <#ty as #sdk::AbiArg>::Wire});
                        inputs_iface_impl.push(quote! {#name: #ty});
                        inputs_iface_impl_args
                            .push(quote! {<#ty as #sdk::AbiArg>::as_wire(&#name)});
                        feat_call_args.push(quote! { #name });
                    },
                }
            }

            let ret = quote! {unsafe { (self.vtable.#ident)(self.instance, #(#inputs_iface_impl_args),*)}};
            let (return_type, returns, bare_return): (
                syn::Type,
                proc_macro2::TokenStream,
                syn::Type,
            ) = match &f.sig.output {
                ReturnType::Default => (parse_quote!(()), parse_quote!(#ret), parse_quote!(())),
                ReturnType::Type(_, ty) => (
                    parse_quote!(<#ty as #sdk::types::plugin_api::abi_types::abi_arg::AbiReturn>::Wire),
                    parse_quote!(unsafe { <#ty as #sdk::types::plugin_api::abi_types::abi_arg::AbiReturn>::from_wire(#ret) }),
                    parse_quote!(#ty),
                ),
            };

            let rt = &f.sig.output;

            vtable_methods.push(quote! {
                pub #ident: unsafe extern "C" fn(#(#inputs_vtable),*) -> #return_type
            });

            iface_methods.push(quote! {
                #(#doc)*
                pub fn #ident(#(#inputs_iface_impl),*) #rt {
                    #returns
                }
            });

            // All plugins call
            let host_iface_all_name = format_ident!("{ident}_all");
            host_iface_methods.push(quote! {
                    #(#doc)*
                    pub async fn #host_iface_all_name(#(#inputs_iface_impl),*) ->
                    Vec<(String, Result<#bare_return, #sdk::host_interface::HostCallError>)> {
                        self.call_all(move |#mut_closure_host_call feat| feat.#ident(#(#feat_call_args),*)).await
                    }
                });

            // Single call
            let host_iface_all_name = format_ident!("{ident}_single");
            let mut inputs_host_iface_impl = inputs_iface_impl.clone();
            inputs_host_iface_impl.insert(1, quote! {plugin_id: &str});
            host_iface_methods.push(quote! {
                    #(#doc)*
                    pub async fn #host_iface_all_name(#(#inputs_host_iface_impl),*) ->
                    Result<#bare_return, #sdk::host_interface::HostCallError> {
                        self.call_one(&plugin_id, move |#mut_closure_host_call feat| feat.#ident(#(#feat_call_args),*)).await
                    }
                });
        }
    }

    // ------------ Marking --------------

    let m = format_ident!("__FEAT_NAME__{feat_ident}");
    let marker: TraitItem = parse_quote! {
        #[doc(hidden)]
        const #m: () = ();
    };
    item_trait.items.push(marker);

    // -----------------------------------
    let symbol_bytes = LitByteStr::new(feat_ident.to_string().as_bytes(), feat_ident.span());
    let base = &item_trait.ident;
    let struct_name = format_ident!("{base}ABI");

    // PluginLifecycle -> Lifecycle
    let binding_struct_name = match strip_plugin_prefix(&item_trait.ident) {
        Ok(n) => n,
        Err(e) => return e.into_compile_error().into(),
    };

    quote! {
        #item_trait

        #[repr(C)]
        pub struct #struct_name {
            #(#vtable_methods),*
        }

        pub struct #binding_struct_name;

        unsafe impl #sdk::interface::Feature for #binding_struct_name {
            type VTable = #struct_name;
            const SYMBOL: &'static [u8] = #symbol_bytes;
        }

        impl #sdk::interface::Interface<'_, #binding_struct_name> {
            #(#iface_methods)*
        }

        impl #sdk::host_interface::PluginHostInterface<#binding_struct_name> {
            #(#host_iface_methods)*
        }
    }
    .into()
}

#[proc_macro_derive(Abi)]
pub fn derive_abi(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);

    let syn::Data::Struct(data) = &input.data else {
        return syn::Error::new_spanned(&input.ident, "AbiReturn requires a struct")
            .into_compile_error()
            .into();
    };

    let syn::Fields::Named(fields) = &data.fields else {
        return syn::Error::new_spanned(&data.fields, "AbiReturn requires named fields")
            .into_compile_error()
            .into();
    };

    let sdk = get_sdk_path();
    let abi_arg = quote!(#sdk::types::plugin_api::abi_types::abi_arg::AbiArg);
    let name = &input.ident;
    let vis = &input.vis;
    let wire_name = format_ident!("{name}Wire");

    let mut wire_fields = Vec::new();
    let mut encode_fields = Vec::new();
    let mut decode_fields = Vec::new();

    for field in &fields.named {
        let field_name = field.ident.as_ref().expect("named field");
        let ty = &field.ty;

        wire_fields.push(quote! {
            #field_name: <#ty as #abi_arg>::Wire
        });

        encode_fields.push(quote! {
            #field_name: <#ty as #abi_arg>::as_wire(&self.#field_name)
        });

        decode_fields.push(quote! {
            #field_name: unsafe {
                <#ty as #abi_arg>::from_wire(wire.#field_name)
            }
        });
    }

    quote! {
        #[doc(hidden)]
        #[repr(C)]
        #vis struct #wire_name {
            #(#wire_fields,)*
        }

        unsafe impl #abi_arg for #name {
            type Wire = #wire_name;

            fn as_wire(&self) -> Self::Wire {
                #wire_name {
                    #(#encode_fields,)*
                }
            }

            unsafe fn from_wire(wire: Self::Wire) -> Self {
                Self {
                    #(#decode_fields,)*
                }
            }
        }
    }
    .into()
}

#[proc_macro_derive(AbiReturn)]
pub fn derive_abi_return(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);

    let syn::Data::Struct(data) = &input.data else {
        return syn::Error::new_spanned(&input.ident, "AbiReturn requires a struct")
            .into_compile_error()
            .into();
    };

    let syn::Fields::Named(fields) = &data.fields else {
        return syn::Error::new_spanned(&data.fields, "AbiReturn requires named fields")
            .into_compile_error()
            .into();
    };

    let sdk = get_sdk_path();
    let abi_return = quote!(#sdk::types::plugin_api::abi_types::abi_arg::AbiReturn);
    let name = &input.ident;
    let vis = &input.vis;
    let wire_name = format_ident!("{name}Wire");

    let mut wire_fields = Vec::new();
    let mut encode_fields = Vec::new();
    let mut decode_fields = Vec::new();

    for field in &fields.named {
        let field_name = field.ident.as_ref().expect("named field");
        let ty = &field.ty;

        wire_fields.push(quote! {
            #field_name: <#ty as #abi_return>::Wire
        });

        encode_fields.push(quote! {
            #field_name: <#ty as #abi_return>::into_wire(self.#field_name)
        });

        decode_fields.push(quote! {
            #field_name: unsafe {
                <#ty as #abi_return>::from_wire(wire.#field_name)
            }
        });
    }

    quote! {
        #[doc(hidden)]
        #[repr(C)]
        #vis struct #wire_name {
            #(#wire_fields,)*
        }

        unsafe impl #abi_return for #name {
            type Wire = #wire_name;

            fn into_wire(self) -> Self::Wire {
                #wire_name {
                    #(#encode_fields,)*
                }
            }

            unsafe fn from_wire(wire: Self::Wire) -> Self {
                Self {
                    #(#decode_fields,)*
                }
            }
        }
    }
    .into()
}
