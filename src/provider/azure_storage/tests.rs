use super::*;

fn config(
    connection_string: Option<&str>,
    account_name: Option<&str>,
) -> AzureStorageProviderConfig {
    AzureStorageProviderConfig {
        connection_string: connection_string.map(str::to_string),
        account_name: account_name.map(str::to_string),
        container: "releases".to_string(),
        prefix: None,
    }
}

#[test]
fn key_bearing_connection_string_uses_connection_string_auth() {
    let raw = "DefaultEndpointsProtocol=https;AccountName=acc;AccountKey=a2V5;EndpointSuffix=core.windows.net";
    let auth = resolve_auth(&config(Some(raw), None)).unwrap();
    assert_eq!(auth, AzureAuth::ConnectionString(raw.to_string()));
}

#[test]
fn sas_connection_string_uses_connection_string_auth() {
    let raw = "BlobEndpoint=https://acc.blob.core.windows.net;AccountName=acc;SharedAccessSignature=sv=2022-11-02&sig=abc";
    let auth = resolve_auth(&config(Some(raw), None)).unwrap();
    assert_eq!(auth, AzureAuth::ConnectionString(raw.to_string()));
}

#[test]
fn account_name_uses_iam() {
    let auth = resolve_auth(&config(None, Some("myaccount"))).unwrap();
    assert_eq!(
        auth,
        AzureAuth::Iam {
            account_name: "myaccount".to_string()
        }
    );
}

#[test]
fn keyless_connection_string_uses_iam_compat() {
    let auth = resolve_auth(&config(Some("AccountName=myaccount"), None)).unwrap();
    assert_eq!(
        auth,
        AzureAuth::Iam {
            account_name: "myaccount".to_string()
        }
    );
}

#[test]
fn keyless_connection_string_without_account_name_errors() {
    let err = resolve_auth(&config(Some("EndpointSuffix=core.windows.net"), None))
        .unwrap_err()
        .to_string();
    assert!(err.contains("AccountName"), "unexpected error: {err}");
}

#[test]
fn both_settings_error() {
    let err = resolve_auth(&config(
        Some("AccountName=acc;AccountKey=a2V5"),
        Some("other"),
    ))
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("PROVIDER__CONNECTION_STRING") && err.contains("PROVIDER__ACCOUNT_NAME"),
        "unexpected error: {err}"
    );
}

#[test]
fn neither_setting_errors() {
    let err = resolve_auth(&config(None, None)).unwrap_err().to_string();
    assert!(
        err.contains("PROVIDER__CONNECTION_STRING") && err.contains("PROVIDER__ACCOUNT_NAME"),
        "unexpected error: {err}"
    );
}

#[test]
fn empty_connection_string_with_account_name_uses_iam() {
    let auth = resolve_auth(&config(Some("  "), Some("myaccount"))).unwrap();
    assert_eq!(
        auth,
        AzureAuth::Iam {
            account_name: "myaccount".to_string()
        }
    );
}

#[test]
fn empty_account_name_with_key_string_uses_connection_string_auth() {
    let raw = "AccountName=acc;AccountKey=a2V5";
    let auth = resolve_auth(&config(Some(raw), Some(""))).unwrap();
    assert_eq!(auth, AzureAuth::ConnectionString(raw.to_string()));
}

#[test]
fn shared_key_string_to_sign_canonicalizes_headers_and_query() {
    let policy = AzureSharedKeyPolicy::new("devstoreaccount1", "a2V5");
    let url = Url::parse(
        "http://127.0.0.1:10000/devstoreaccount1/releases?restype=container&comp=list&prefix=some/prefix/",
    )
    .unwrap();
    let mut request = Request::new(url, azure_core::http::Method::Get);
    request.insert_header("x-ms-version", "2025-01-05");
    request.insert_header("x-ms-date", "Sun, 17 Aug 2026 10:00:00 GMT");
    request.insert_header("accept", "application/xml");

    let string_to_sign = policy.string_to_sign(&request);
    assert_eq!(
        string_to_sign,
        "GET\n\n\n\n\n\n\n\n\n\n\n\n\
         x-ms-date:Sun, 17 Aug 2026 10:00:00 GMT\n\
         x-ms-version:2025-01-05\n\
         /devstoreaccount1/devstoreaccount1/releases\
         \ncomp:list\nprefix:some/prefix/\nrestype:container"
    );
}
