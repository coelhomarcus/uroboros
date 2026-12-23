//! The files of the app on Google Drive: finding, sending, bringing back and binning them.

use chrono::{DateTime, Utc};
use reqwest::{Client, Method, RequestBuilder, header};
use serde::Deserialize;
use serde_json::json;

use super::{Endpoints, Error, REQUEST_TIMEOUT, Result, TRANSFER_TIMEOUT, read};

const FOLDER_TYPE: &str = "application/vnd.google-apps.folder";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub id: String,
    pub name: String,
    pub modified_time: DateTime<Utc>,
    /// In bytes, which Google writes as text. A folder has none.
    #[serde(default)]
    size: Option<String>,
}

impl File {
    pub fn size(&self) -> u64 {
        (self.size.as_deref())
            .and_then(|size| size.parse().ok())
            .unwrap_or(0)
    }
}

/// Drive for as long as an access token lasts, about an hour.
pub struct Files<'a> {
    pub http: &'a Client,
    pub endpoints: &'a Endpoints,
    pub token: String,
}

impl Files<'_> {
    fn request(&self, method: Method, url: &str) -> RequestBuilder {
        self.http
            .request(method, url)
            .timeout(REQUEST_TIMEOUT)
            .bearer_auth(&self.token)
    }

    /// The address of the account, else its name.
    pub async fn account(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct About {
            user: User,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        #[derive(Default)]
        struct User {
            email_address: String,
            display_name: String,
        }
        let url = format!("{}/drive/v3/about", self.endpoints.api);
        let request = (self.request(Method::GET, &url))
            .query(&[("fields", "user(emailAddress,displayName)")]);
        let About { user } = read(request.send().await?).await?.json().await?;
        Ok([user.email_address, user.display_name]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_else(|| "sua conta do Google".into()))
    }

    /// The folder called `name` in `parent`, or at the top of the Drive. It is looked for by its
    /// name every time: the user may have deleted it since.
    pub async fn find_folder(&self, name: &str, parent: Option<&str>) -> Result<Option<String>> {
        let mut query = format!("name = '{name}' and mimeType = '{FOLDER_TYPE}'");
        if let Some(parent) = parent {
            query.push_str(&format!(" and '{parent}' in parents"));
        }
        // The oldest, if there is more than one, so that it is always the same.
        let folders = self.search(&query).await?;
        Ok((folders.into_iter())
            .min_by_key(|folder| folder.modified_time)
            .map(|folder| folder.id))
    }

    pub async fn folder(&self, name: &str, parent: Option<&str>) -> Result<String> {
        if let Some(id) = self.find_folder(name, parent).await? {
            return Ok(id);
        }
        #[derive(Deserialize)]
        struct Created {
            id: String,
        }
        let mut folder = json!({ "name": name, "mimeType": FOLDER_TYPE });
        if let Some(parent) = parent {
            folder["parents"] = json!([parent]);
        }
        let url = format!("{}/drive/v3/files", self.endpoints.api);
        let request = self.request(Method::POST, &url).json(&folder);
        let created: Created = read(request.send().await?).await?.json().await?;
        Ok(created.id)
    }

    pub async fn list(&self, folder: &str) -> Result<Vec<File>> {
        self.search(&format!("'{folder}' in parents")).await
    }

    async fn search(&self, query: &str) -> Result<Vec<File>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            #[serde(default)]
            next_page_token: Option<String>,
            files: Vec<File>,
        }
        let url = format!("{}/drive/v3/files", self.endpoints.api);
        let query = format!("{query} and trashed = false");
        let mut files = Vec::new();
        let mut next = None;
        loop {
            let mut request = self.request(Method::GET, &url).query(&[
                ("q", query.as_str()),
                ("pageSize", "1000"),
                ("fields", "nextPageToken,files(id,name,size,modifiedTime)"),
            ]);
            if let Some(token) = &next {
                request = request.query(&[("pageToken", token)]);
            }
            let page: Page = read(request.send().await?).await?.json().await?;
            files.extend(page.files);
            next = page.next_page_token.filter(|token| !token.is_empty());
            if next.is_none() {
                return Ok(files);
            }
        }
    }

    /// Makes the file `name` in `folder`, or replaces what is in `existing`. Google keeps nothing of
    /// one that did not arrive whole.
    pub async fn upload(
        &self,
        folder: &str,
        existing: Option<&str>,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<()> {
        let url = format!("{}/upload/drive/v3/files", self.endpoints.api);
        let request = match existing {
            Some(id) => (self.request(Method::PATCH, &format!("{url}/{id}"))).json(&json!({})),
            None => (self.request(Method::POST, &url))
                .json(&json!({ "name": name, "parents": [folder] })),
        };
        let request = (request.query(&[("uploadType", "resumable")]))
            .header("X-Upload-Content-Type", content_type(name));
        let response = read(request.send().await?).await?;
        let session = (response.headers().get(header::LOCATION))
            .and_then(|location| location.to_str().ok())
            .ok_or_else(|| Error::Refused("não disse para onde enviar o arquivo".into()))?;
        // The address is the key of the upload: it takes no token.
        let request = (self.http.put(session))
            .timeout(TRANSFER_TIMEOUT)
            .header(header::CONTENT_TYPE, content_type(name))
            .body(bytes);
        read(request.send().await?).await.map(drop)
    }

    pub async fn download(&self, file: &File, most: u64) -> Result<Vec<u8>> {
        let too_big = || Error::Other(format!("{} é grande demais", file.name));
        if file.size() > most {
            return Err(too_big());
        }
        let url = format!("{}/drive/v3/files/{}", self.endpoints.api, file.id);
        let request = (self.request(Method::GET, &url))
            .timeout(TRANSFER_TIMEOUT)
            .query(&[("alt", "media")]);
        let mut response = read(request.send().await?).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() as u64 > most {
                return Err(too_big());
            }
        }
        Ok(bytes)
    }

    /// To the bin of the Drive, where the user finds it for another 30 days.
    pub async fn bin(&self, file: &File) -> Result<()> {
        let url = format!("{}/drive/v3/files/{}", self.endpoints.api, file.id);
        let request = (self.request(Method::PATCH, &url)).json(&json!({ "trashed": true }));
        read(request.send().await?).await.map(drop)
    }
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "application/octet-stream",
    }
}
