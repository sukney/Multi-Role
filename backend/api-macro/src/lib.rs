//! API 路由与文档辅助过程宏。
//!
//! `#[api_route(...)]` 同时生成 utoipa 文档注解与自动路由注册。
//! `#[query_params]` 放在 `#[api_route(...)]` 外层，自动把 handler 中的
//! `AppQuery<T>` 查询参数类型合并到 utoipa 的 `params(...)` 中。
//! `#[skip_operation_log]` 同样放在 `#[api_route(...)]` 外层，排除高频接口的操作日志。

use proc_macro::TokenStream;
use proc_macro2::{Delimiter, Group, Ident, TokenStream as TokenStream2, TokenTree};
use quote::{format_ident, quote, ToTokens};
use syn::{
    parse_macro_input, punctuated::Punctuated, Attribute, Data, DeriveInput, Expr, Field, FnArg,
    GenericArgument, ItemFn, Lit, LitStr, Meta, PatType, PathArguments, Token, Type,
};

/// 声明一个同时生成 OpenAPI 文档和自动注册路由的 handler。
///
/// 第一个参数为 HTTP 方法，`path` 必须以 `/platform/` 开头。
/// `permission = "资源:动作"` 或 `access = "public|authenticated"` 必须二选一。
/// `skip_operation_log = true` 可排除操作日志，5xx 错误日志仍会记录。
/// 其余参数原样传递给 `#[utoipa::path]`。
#[proc_macro_attribute]
pub fn api_route(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut function = parse_macro_input!(item as ItemFn);
    let args = parse_macro_input!(attr with Punctuated::<Meta, Token![,]>::parse_terminated);
    let original_args = args.clone();
    let mut args = args.into_iter();
    let Some(Meta::Path(method)) = args.next() else {
        return syn::Error::new_spanned(
            &function.sig.ident,
            "api_route 的第一个参数必须是 get/post/put/delete/patch/head/options",
        )
        .to_compile_error()
        .into();
    };
    let Some(method_name) = method.get_ident() else {
        return syn::Error::new_spanned(&method, "api_route 的 HTTP 方法必须是标识符")
            .to_compile_error()
            .into();
    };
    let method_variant = match method_name.to_string().as_str() {
        "get" => "Get",
        "post" => "Post",
        "put" => "Put",
        "delete" => "Delete",
        "patch" => "Patch",
        "head" => "Head",
        "options" => "Options",
        _ => {
            return syn::Error::new_spanned(
                method_name,
                "api_route 仅支持 get/post/put/delete/patch/head/options",
            )
            .to_compile_error()
            .into()
        }
    };

    let metadata = match RouteMetadata::parse(args.collect()) {
        Ok(metadata) => metadata,
        Err(error) => return error.to_compile_error().into(),
    };
    let path = metadata.path.value();
    if !path.starts_with("/platform/") {
        return syn::Error::new_spanned(
            &function.sig.ident,
            "api_route path 必须以 /platform/ 开头",
        )
        .to_compile_error()
        .into();
    }

    // 从原始 token 中提取 path，避免 utoipa 的 responses/security 等复杂参数被重新格式化。
    let path_meta = original_args
        .iter()
        .find(|arg| matches!(arg, Meta::NameValue(value) if value.path.is_ident("path")))
        .expect("path was validated above")
        .clone();
    let rest = original_args
        .into_iter()
        .skip(1)
        .filter(|arg| {
            !matches!(arg, Meta::NameValue(value) if matches!(value.path.get_ident().map(ToString::to_string).as_deref(), Some("path" | "permission" | "access" | "skip_operation_log")))
        })
        .collect::<Vec<_>>();
    let query_parameter_types = function
        .sig
        .inputs
        .iter()
        .filter_map(app_query_type)
        .collect::<Vec<_>>();
    let handler = &function.sig.ident;
    let document_type = format_ident!("__api_document_type_{}", handler);
    let openapi_attribute: Attribute = syn::parse_quote! {
        #[utoipa::path(#method, #path_meta, impl_for = #document_type, #(#rest),*)]
    };
    function.attrs.push(openapi_attribute);

    let install = format_ident!("__api_route_{}", handler);
    let document = format_ident!("__api_document_{}", handler);
    let method_variant = Ident::new(method_variant, method_name.span());
    let scope = quote!(crate::shared::routes::RouteScope::Platform);
    let access = match (&metadata.permission, &metadata.access) {
        (Some(permission), _) => {
            quote!(crate::shared::routes::RouteAccess::Permission(#permission))
        }
        (None, Some(access)) => match access.value().as_str() {
            "public" => quote!(crate::shared::routes::RouteAccess::Public),
            "authenticated" => quote!(crate::shared::routes::RouteAccess::Authenticated),
            _ => unreachable!("access was validated above"),
        },
        _ => unreachable!("access metadata was validated above"),
    };
    let required_permission = metadata.permission.as_ref().map_or_else(
        || quote!(None),
        |permission| {
            let value = permission.value();
            quote!(Some(#value))
        },
    );
    let summary = metadata.summary.as_ref().map_or_else(
        || quote!(None),
        |summary| {
            let value = summary.value();
            quote!(Some(#value))
        },
    );
    let skip_operation_log = metadata.skip_operation_log;
    let registration = quote! {
        #[doc(hidden)]
        #[allow(dead_code, non_camel_case_types)]
        #[derive(Clone)]
        pub struct #document_type;

        #[allow(dead_code)]
        fn #install(routes: &mut crate::shared::routes::RouteMap) {
            crate::shared::routes::install_route(
                routes,
                #path,
                crate::shared::routes::RouteMethod::#method_variant,
                #handler,
            );
        }

        #[allow(dead_code)]
        fn #document(
            paths: &mut utoipa::openapi::Paths,
            components: &mut utoipa::openapi::Components,
        ) {
            crate::shared::openapi::register_route_document(paths, components, #document_type);
            #(
                components
                    .schemas
                    .entry(<#query_parameter_types as utoipa::ToSchema>::name().into_owned())
                    .or_insert_with(<#query_parameter_types as utoipa::PartialSchema>::schema);
            )*
        }

        ::inventory::submit! {
            crate::shared::routes::RouteRegistration {
                scope: #scope,
                path: #path,
                method: crate::shared::routes::RouteMethod::#method_variant,
                handler: concat!(module_path!(), "::", stringify!(#handler)),
                required_permission: #required_permission,
                access: #access,
                summary: #summary,
                skip_operation_log: #skip_operation_log,
                install: #install,
                document: #document,
            }
        }
    };

    quote! {
        #function
        #registration
    }
    .into()
}

/// 排除高频接口的操作日志；登录日志与 5xx 错误日志不受影响。
///
/// 必须放在 `#[api_route(...)]` 外层：
///
/// ```ignore
/// #[axboot_api_macro::skip_operation_log]
/// #[axboot_api_macro::api_route(post, path = "/platform/example", access = "authenticated")]
/// pub async fn example() {}
/// ```
#[proc_macro_attribute]
pub fn skip_operation_log(args: TokenStream, item: TokenStream) -> TokenStream {
    let args: TokenStream2 = args.into();
    if !args.is_empty() {
        return syn::Error::new_spanned(args, "skip_operation_log 不接受参数")
            .to_compile_error()
            .into();
    }

    let mut function = parse_macro_input!(item as ItemFn);
    if let Err(error) = mark_skip_operation_log(&mut function) {
        return error.to_compile_error().into();
    }
    function.to_token_stream().into()
}

fn mark_skip_operation_log(function: &mut ItemFn) -> syn::Result<()> {
    let route = function
        .attrs
        .iter_mut()
        .find(|attribute| {
            attribute
                .path()
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "api_route")
        })
        .ok_or_else(|| {
            syn::Error::new_spanned(
                &function.sig.ident,
                "#[skip_operation_log] 必须放在 #[api_route(...)] 外层",
            )
        })?;
    let Meta::List(route) = &mut route.meta else {
        return Err(syn::Error::new_spanned(
            route,
            "api_route 必须使用圆括号参数",
        ));
    };
    if needs_comma(&route.tokens) {
        route.tokens.extend(quote!(,));
    }
    route.tokens.extend(quote!(skip_operation_log = true));
    Ok(())
}

struct RouteMetadata {
    path: LitStr,
    permission: Option<LitStr>,
    access: Option<LitStr>,
    summary: Option<LitStr>,
    skip_operation_log: bool,
}

impl RouteMetadata {
    fn parse(args: Punctuated<Meta, Token![,]>) -> syn::Result<Self> {
        let mut path = None;
        let mut permission = None;
        let mut access = None;
        let mut summary = None;
        let mut skip_operation_log = None;
        for arg in args {
            match arg {
                Meta::NameValue(value) if value.path.is_ident("path") => {
                    set_once(&mut path, string_literal(&value, "path")?, "path")?;
                }
                Meta::NameValue(value) if value.path.is_ident("permission") => {
                    let literal = string_literal(&value, "permission")?;
                    validate_permission_code(&literal.value())
                        .map_err(|message| syn::Error::new_spanned(&literal, message))?;
                    set_once(&mut permission, literal, "permission")?;
                }
                Meta::NameValue(value) if value.path.is_ident("access") => {
                    let literal = string_literal(&value, "access")?;
                    if !matches!(literal.value().as_str(), "public" | "authenticated") {
                        return Err(syn::Error::new_spanned(
                            &literal,
                            "api_route access 只能是 public 或 authenticated",
                        ));
                    }
                    set_once(&mut access, literal, "access")?;
                }
                Meta::NameValue(value) if value.path.is_ident("summary") => {
                    set_once(&mut summary, string_literal(&value, "summary")?, "summary")?;
                }
                Meta::NameValue(value) if value.path.is_ident("skip_operation_log") => {
                    let Expr::Lit(literal) = &value.value else {
                        return Err(syn::Error::new_spanned(
                            &value.value,
                            "api_route skip_operation_log 必须是布尔字面量",
                        ));
                    };
                    let Lit::Bool(enabled) = &literal.lit else {
                        return Err(syn::Error::new_spanned(
                            literal,
                            "api_route skip_operation_log 必须是布尔字面量",
                        ));
                    };
                    set_once(
                        &mut skip_operation_log,
                        enabled.value(),
                        "skip_operation_log",
                    )?;
                }
                Meta::Path(extra_method)
                    if matches!(
                        extra_method.get_ident().map(ToString::to_string).as_deref(),
                        Some("get" | "post" | "put" | "delete" | "patch" | "head" | "options")
                    ) =>
                {
                    return Err(syn::Error::new_spanned(
                        extra_method,
                        "api_route 一个 handler 只能声明一个 HTTP 方法",
                    ));
                }
                _ => {}
            }
        }
        let path = path.ok_or_else(|| {
            syn::Error::new_spanned(
                LitStr::new("api_route", proc_macro2::Span::call_site()),
                "api_route 缺少 path 参数",
            )
        })?;
        if permission.is_some() && access.is_some() {
            return Err(syn::Error::new_spanned(
                &path,
                "api_route permission 与 access 互斥",
            ));
        }
        if permission.is_none() && access.is_none() {
            return Err(syn::Error::new_spanned(
                &path,
                "api_route 必须声明 permission 或 access",
            ));
        }
        Ok(Self {
            path,
            permission,
            access,
            summary,
            skip_operation_log: skip_operation_log.unwrap_or(false),
        })
    }
}

fn string_literal(value: &syn::MetaNameValue, name: &str) -> syn::Result<LitStr> {
    let Expr::Lit(literal) = &value.value else {
        return Err(syn::Error::new_spanned(
            &value.value,
            format!("api_route {name} 必须是字符串字面量"),
        ));
    };
    let Lit::Str(literal) = &literal.lit else {
        return Err(syn::Error::new_spanned(
            &value.value,
            format!("api_route {name} 必须是字符串字面量"),
        ));
    };
    Ok(literal.clone())
}

fn set_once<T>(slot: &mut Option<T>, value: T, name: &str) -> syn::Result<()> {
    if slot.replace(value).is_some() {
        Err(syn::Error::new_spanned(
            name,
            format!("api_route 重复声明 {name}"),
        ))
    } else {
        Ok(())
    }
}

fn validate_permission_code(code: &str) -> Result<(), String> {
    let valid = code.len() <= 100
        && code.split_once(':').is_some_and(|(resource, action)| {
            !resource.is_empty()
                && !action.is_empty()
                && !action.contains(':')
                && [resource, action].iter().all(|part| {
                    part.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                    })
                })
        });
    if valid {
        Ok(())
    } else {
        Err("权限码格式必须为 <资源>:<动作>，使用小写字母、数字、下划线，最大长度 100".into())
    }
}

/// 根据字段上的 `#[schema(...)]` / `#[param(...)]` 约束自动生成 `ValidateRequest` 实现。
///
/// 支持 `required`、`min_length`、`max_length`、`min_items` 和 `max_items`。
/// 校验提示优先读取字段文档注释中冒号或括号前的简短名称，否则使用字段名。
/// 带 `#[validate_request(manual)]` 的结构体只生成 `validate_schema`，由手写实现复用字段校验。
#[proc_macro_derive(ValidateRequest, attributes(schema, param, validate_request))]
pub fn derive_validate_request(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let Data::Struct(data) = input.data else {
        return syn::Error::new_spanned(&input.ident, "ValidateRequest 只能用于结构体")
            .to_compile_error()
            .into();
    };

    let mut checks = Vec::new();
    for field in &data.fields {
        let Some(field_ident) = &field.ident else {
            continue;
        };
        let constraints = match SchemaConstraints::parse(field) {
            Ok(constraints) => constraints,
            Err(error) => return error.to_compile_error().into(),
        };
        let label = LitStr::new(
            &constraints
                .label
                .clone()
                .unwrap_or_else(|| field_ident.to_string()),
            field_ident.span(),
        );
        checks.push(generate_field_checks(
            field_ident,
            &field.ty,
            &constraints,
            label,
        ));
    }

    let ident = input.ident;
    let schema_impl = quote! {
        impl #ident {
            /// 执行字段注解中声明的必填、长度和数量约束。
            pub fn validate_schema(&self) -> crate::shared::errors::AppResult<()> {
                #(#checks)*
                Ok(())
            }
        }
    };
    let manual = input
        .attrs
        .iter()
        .any(|attribute| attribute.path().is_ident("validate_request"));
    let trait_impl = if manual {
        TokenStream2::new()
    } else {
        quote! {
            impl crate::shared::response::ValidateRequest for #ident {
                fn validate_request(&self) -> crate::shared::errors::AppResult<()> {
                    self.validate_schema()
                }
            }
        }
    };
    quote! {
        #schema_impl
        #trait_impl
    }
    .into()
}

#[derive(Default)]
struct SchemaConstraints {
    label: Option<String>,
    required: bool,
    min_length: Option<u64>,
    max_length: Option<u64>,
    min_items: Option<u64>,
    max_items: Option<u64>,
}

impl SchemaConstraints {
    fn parse(field: &Field) -> syn::Result<Self> {
        let mut constraints = Self::default();
        for attribute in &field.attrs {
            if attribute.path().is_ident("doc") {
                if let Meta::NameValue(value) = &attribute.meta {
                    if let Expr::Lit(literal) = &value.value {
                        if let Lit::Str(doc) = &literal.lit {
                            let label = doc_label(&doc.value());
                            if !label.is_empty() {
                                constraints.label.get_or_insert(label);
                            }
                        }
                    }
                }
                continue;
            }
            if attribute.path().is_ident("schema") || attribute.path().is_ident("param") {
                let Meta::List(list) = &attribute.meta else {
                    continue;
                };
                for segment in split_attribute_args(&list.tokens) {
                    let mut tokens = segment.into_iter();
                    let Some(TokenTree::Ident(key)) = tokens.next() else {
                        continue;
                    };
                    let Some(TokenTree::Punct(equals)) = tokens.next() else {
                        continue;
                    };
                    if equals.as_char() != '=' {
                        continue;
                    }
                    let value: TokenStream2 = tokens.collect();
                    match key.to_string().as_str() {
                        "required" => {
                            if let Ok(Lit::Bool(required)) = syn::parse2::<Lit>(value) {
                                constraints.required = required.value;
                            }
                        }
                        "min_length" => constraints.min_length = Some(parse_u64_tokens(value)?),
                        "max_length" => constraints.max_length = Some(parse_u64_tokens(value)?),
                        "min_items" => constraints.min_items = Some(parse_u64_tokens(value)?),
                        "max_items" => constraints.max_items = Some(parse_u64_tokens(value)?),
                        _ => {}
                    }
                }
                continue;
            }
            if !attribute.path().is_ident("doc") {
                continue;
            }
            let Meta::NameValue(value) = &attribute.meta else {
                continue;
            };
            if let Expr::Lit(literal) = &value.value {
                if let Lit::Str(doc) = &literal.lit {
                    let label = doc_label(&doc.value());
                    if !label.is_empty() {
                        constraints.label.get_or_insert(label);
                    }
                }
            }
        }
        Ok(constraints)
    }
}

fn doc_label(doc: &str) -> String {
    let text = doc.trim();
    text.split(['：', ':', '（', '('])
        .next()
        .unwrap_or(text)
        .trim()
        .to_string()
}

fn split_attribute_args(tokens: &TokenStream2) -> Vec<Vec<TokenTree>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut angle_depth = 0usize;
    for token in tokens.clone() {
        if let TokenTree::Punct(punct) = &token {
            match punct.as_char() {
                '<' => angle_depth += 1,
                '>' => angle_depth = angle_depth.saturating_sub(1),
                ',' if angle_depth == 0 => {
                    if !current.is_empty() {
                        segments.push(std::mem::take(&mut current));
                    }
                    continue;
                }
                _ => {}
            }
        }
        current.push(token);
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn parse_u64_tokens(tokens: TokenStream2) -> syn::Result<u64> {
    match syn::parse2::<Lit>(tokens)? {
        Lit::Int(value) => value.base10_parse(),
        other => Err(syn::Error::new_spanned(
            other,
            "schema 长度约束必须是非负整数字面量",
        )),
    }
}

fn generate_field_checks(
    field: &Ident,
    ty: &Type,
    constraints: &SchemaConstraints,
    label: LitStr,
) -> TokenStream2 {
    match field_kind(ty) {
        FieldKind::String => generate_string_checks(field, constraints, label),
        FieldKind::OptionString => {
            let mut checks = TokenStream2::new();
            if constraints.required {
                checks.extend(quote! {
                    if self.#field.as_deref().map(str::trim).unwrap_or_default().is_empty() {
                        return Err(crate::shared::errors::AppError::Validation(
                            concat!(#label, "不能为空").to_string(),
                        ));
                    }
                });
            }
            if constraints.min_length.is_some() || constraints.max_length.is_some() {
                let value_checks = generate_string_value_checks(quote!(value), constraints, label);
                checks.extend(quote! {
                    if let Some(value) = self.#field.as_deref() {
                        #value_checks
                    }
                });
            }
            checks
        }
        FieldKind::Vec => generate_vec_checks(field, constraints, label),
        FieldKind::OptionVec => {
            let mut checks = TokenStream2::new();
            if constraints.required {
                checks.extend(quote! {
                    if self.#field.as_ref().map_or(true, Vec::is_empty) {
                        return Err(crate::shared::errors::AppError::Validation(
                            concat!(#label, "不能为空").to_string(),
                        ));
                    }
                });
            }
            if constraints.min_items.is_some() || constraints.max_items.is_some() {
                let value_checks = generate_vec_value_checks(quote!(values), constraints, label);
                checks.extend(quote! {
                    if let Some(values) = self.#field.as_ref() {
                        #value_checks
                    }
                });
            }
            checks
        }
        FieldKind::Other => TokenStream2::new(),
    }
}

fn generate_string_checks(
    field: &Ident,
    constraints: &SchemaConstraints,
    label: LitStr,
) -> TokenStream2 {
    let mut checks = TokenStream2::new();
    if constraints.required {
        checks.extend(quote! {
            if self.#field.trim().is_empty() {
                return Err(crate::shared::errors::AppError::Validation(
                    concat!(#label, "不能为空").to_string(),
                ));
            }
        });
    }
    if constraints.min_length.is_some() || constraints.max_length.is_some() {
        let value_checks = generate_string_value_checks(quote!(value), constraints, label);
        checks.extend(quote! {
            {
                let value = self.#field.trim();
                #value_checks
            }
        });
    }
    checks
}

fn generate_string_value_checks(
    value: TokenStream2,
    constraints: &SchemaConstraints,
    label: LitStr,
) -> TokenStream2 {
    let mut checks = TokenStream2::new();
    if let Some(min_length) = constraints.min_length {
        checks.extend(quote! {
            if (#value.chars().count() as u64) < #min_length {
                return Err(crate::shared::errors::AppError::Validation(format!(
                    "{}长度不能少于 {} 个字符",
                    #label,
                    #min_length,
                )));
            }
        });
    }
    if let Some(max_length) = constraints.max_length {
        checks.extend(quote! {
            if (#value.chars().count() as u64) > #max_length {
                return Err(crate::shared::errors::AppError::Validation(format!(
                    "{}长度不能超过 {} 个字符",
                    #label,
                    #max_length,
                )));
            }
        });
    }
    checks
}

fn generate_vec_checks(
    field: &Ident,
    constraints: &SchemaConstraints,
    label: LitStr,
) -> TokenStream2 {
    let mut checks = TokenStream2::new();
    if constraints.required {
        checks.extend(quote! {
            if self.#field.is_empty() {
                return Err(crate::shared::errors::AppError::Validation(
                    concat!(#label, "不能为空").to_string(),
                ));
            }
        });
    }
    if constraints.min_items.is_some() || constraints.max_items.is_some() {
        let value_checks = generate_vec_value_checks(quote!(&self.#field), constraints, label);
        checks.extend(quote! {
            #value_checks
        });
    }
    checks
}

fn generate_vec_value_checks(
    values: TokenStream2,
    constraints: &SchemaConstraints,
    label: LitStr,
) -> TokenStream2 {
    let mut checks = TokenStream2::new();
    if let Some(min_items) = constraints.min_items {
        checks.extend(quote! {
            if ((#values).len() as u64) < #min_items {
                return Err(crate::shared::errors::AppError::Validation(format!(
                    "{}至少需要 {} 项",
                    #label,
                    #min_items,
                )));
            }
        });
    }
    if let Some(max_items) = constraints.max_items {
        checks.extend(quote! {
            if ((#values).len() as u64) > #max_items {
                return Err(crate::shared::errors::AppError::Validation(format!(
                    "{}最多允许 {} 项",
                    #label,
                    #max_items,
                )));
            }
        });
    }
    checks
}

enum FieldKind {
    String,
    OptionString,
    Vec,
    OptionVec,
    Other,
}

fn field_kind(ty: &Type) -> FieldKind {
    let Type::Path(type_path) = ty else {
        return FieldKind::Other;
    };
    let Some(segment) = type_path.path.segments.last() else {
        return FieldKind::Other;
    };
    match segment.ident.to_string().as_str() {
        "String" => FieldKind::String,
        "Vec" => FieldKind::Vec,
        "Option" => {
            let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
                return FieldKind::Other;
            };
            let Some(GenericArgument::Type(inner)) = arguments.args.first() else {
                return FieldKind::Other;
            };
            match field_kind(inner) {
                FieldKind::String => FieldKind::OptionString,
                FieldKind::Vec => FieldKind::OptionVec,
                _ => FieldKind::Other,
            }
        }
        _ => FieldKind::Other,
    }
}

#[proc_macro_attribute]
pub fn query_params(_args: TokenStream, item: TokenStream) -> TokenStream {
    let mut function = parse_macro_input!(item as ItemFn);
    let query_types: Vec<Type> = function
        .sig
        .inputs
        .iter()
        .filter_map(app_query_type)
        .collect();

    if query_types.is_empty() {
        return syn::Error::new_spanned(
            &function.sig.ident,
            "#[query_params] 需要至少一个 AppQuery<T> 参数",
        )
        .to_compile_error()
        .into();
    }

    let Some(path_attribute) = function.attrs.iter_mut().find(|attribute| {
        let segments = &attribute.path().segments;
        (segments.len() == 2 && segments[0].ident == "utoipa" && segments[1].ident == "path")
            || (segments.len() == 2
                && segments[0].ident == "axboot_api_macro"
                && segments[1].ident == "api_route")
    }) else {
        return syn::Error::new_spanned(
            &function.sig.ident,
            "#[query_params] 必须与 #[api_route(...)] 或 #[utoipa::path(...)] 一起使用，并放在后者外层",
        )
        .to_compile_error()
        .into();
    };

    if let Err(error) = merge_query_params(path_attribute, &query_types) {
        return error.to_compile_error().into();
    }

    function.to_token_stream().into()
}

fn app_query_type(argument: &FnArg) -> Option<Type> {
    let FnArg::Typed(PatType { ty, .. }) = argument else {
        return None;
    };
    let Type::Path(type_path) = ty.as_ref() else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    if segment.ident != "AppQuery" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(ty) => Some(ty.clone()),
        _ => None,
    })
}

fn merge_query_params(attribute: &mut Attribute, query_types: &[Type]) -> syn::Result<()> {
    let Meta::List(meta) = &mut attribute.meta else {
        return Err(syn::Error::new_spanned(
            attribute,
            "#[query_params] 要求 #[api_route(...)] 或 #[utoipa::path(...)] 使用圆括号",
        ));
    };
    let mut tokens: Vec<TokenTree> = meta.tokens.clone().into_iter().collect();
    let params_index = tokens
        .iter()
        .position(|token| matches!(token, TokenTree::Ident(ident) if ident == "params"));

    if let Some(index) = params_index {
        let Some(TokenTree::Group(group)) = tokens.get(index + 1) else {
            return Err(syn::Error::new_spanned(
                attribute,
                "#[query_params] 无法解析路由 params",
            ));
        };
        if group.delimiter() != Delimiter::Parenthesis {
            return Err(syn::Error::new_spanned(
                attribute,
                "#[query_params] 要求路由 params 使用圆括号",
            ));
        }

        let existing = group.stream();
        let additions: Vec<TokenStream2> = query_types
            .iter()
            .filter(|ty| !contains_query_type(&existing, ty))
            .map(|ty| quote!(#ty))
            .collect();
        if additions.is_empty() {
            return Ok(());
        }

        let mut combined = existing;
        if needs_comma(&combined) {
            combined.extend(quote!(,));
        }
        combined.extend(additions);
        tokens[index + 1] = TokenTree::Group(Group::new(group.delimiter(), combined));
    } else {
        if needs_comma(&meta.tokens) {
            tokens.push(quote!(,).into_iter().next().expect("comma token"));
        }
        tokens.extend(quote!(params(#(#query_types),*)));
    }

    meta.tokens = tokens.into_iter().collect();
    Ok(())
}

fn needs_comma(tokens: &TokenStream2) -> bool {
    if tokens.is_empty() {
        return false;
    }
    !matches!(
        tokens.clone().into_iter().last(),
        Some(TokenTree::Punct(punct)) if punct.as_char() == ','
    )
}

fn contains_query_type(tokens: &TokenStream2, query_type: &Type) -> bool {
    let Some(type_name) = query_type_name(query_type) else {
        return false;
    };
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == type_name,
        TokenTree::Group(group) => contains_query_type(&group.stream(), query_type),
        _ => false,
    })
}

fn query_type_name(query_type: &Type) -> Option<proc_macro2::Ident> {
    let Type::Path(type_path) = query_type else {
        return None;
    };
    type_path
        .path
        .segments
        .last()
        .map(|segment| segment.ident.clone())
}

#[cfg(test)]
mod route_metadata_tests {
    use super::*;
    use syn::parse::Parser;

    fn parse(tokens: TokenStream2) -> syn::Result<RouteMetadata> {
        let args = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(tokens)?;
        RouteMetadata::parse(args)
    }

    #[test]
    fn accepts_permission_and_explicit_access_levels() {
        let permission = parse(quote!(path = "/platform/users", permission = "user:read")).unwrap();
        assert_eq!(permission.permission.unwrap().value(), "user:read");
        assert!(permission.access.is_none());

        for access in ["public", "authenticated"] {
            let metadata = parse(quote!(path = "/platform/me", access = #access)).unwrap();
            assert_eq!(metadata.access.unwrap().value(), access);
        }
    }

    #[test]
    fn rejects_missing_conflicting_or_duplicate_access_metadata() {
        assert!(parse(quote!(path = "/platform/users")).is_err());
        assert!(parse(quote!(
            path = "/platform/users",
            permission = "user:read",
            access = "public"
        ))
        .is_err());
        assert!(parse(quote!(
            path = "/platform/users",
            access = "public",
            access = "authenticated"
        ))
        .is_err());
        assert!(parse(quote!(path = "/platform/users", access = "internal")).is_err());
        assert!(parse(quote!(
            path = "/platform/users",
            permission = "user:read",
            permission = "user:manage"
        ))
        .is_err());
    }

    #[test]
    fn skip_operation_log_annotation_marks_route_metadata() {
        let item = quote! {
            #[axboot_api_macro::api_route(
                post,
                path = "/platform/example",
                access = "authenticated",
                summary = "示例接口"
            )]
            async fn create_ws_ticket() {}
        };
        let mut function: ItemFn = syn::parse2(item).unwrap();
        mark_skip_operation_log(&mut function).unwrap();
        let route = function
            .attrs
            .iter()
            .find(|attribute| {
                attribute
                    .path()
                    .segments
                    .last()
                    .is_some_and(|segment| segment.ident == "api_route")
            })
            .unwrap();
        let Meta::List(route) = &route.meta else {
            panic!("api_route 参数应使用圆括号");
        };
        let args = Punctuated::<Meta, Token![,]>::parse_terminated
            .parse2(route.tokens.clone())
            .unwrap();
        let args = args.into_iter().skip(1).collect();
        assert!(RouteMetadata::parse(args).unwrap().skip_operation_log);
    }

    #[test]
    fn skip_operation_log_metadata_requires_a_single_boolean() {
        assert!(
            !parse(quote!(
                path = "/platform/example",
                access = "authenticated",
                skip_operation_log = false
            ))
            .unwrap()
            .skip_operation_log
        );
        assert!(parse(quote!(
            path = "/platform/example",
            access = "authenticated",
            skip_operation_log = true,
            skip_operation_log = false
        ))
        .is_err());
        assert!(parse(quote!(
            path = "/platform/example",
            access = "authenticated",
            skip_operation_log = "true"
        ))
        .is_err());
    }

    #[test]
    fn rejects_invalid_permission_codes() {
        for code in [
            "",
            "user",
            "user:",
            ":read",
            "User:read",
            "user:Read",
            "user:*",
            "user:read:extra",
            " user:read",
            "user:read ",
            "user-read:read",
        ] {
            assert!(validate_permission_code(code).is_err(), "不应接受 {code:?}");
        }
        assert!(validate_permission_code(&format!("{}:read", "a".repeat(96))).is_err());
        assert!(validate_permission_code("platform_schema:read").is_ok());
        assert!(validate_permission_code("message2:send_all").is_ok());
    }
}
