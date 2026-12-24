/// One file as the content hash sees it: a skill relative path and its raw bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedFile {
    pub path: String,
    pub content: Vec<u8>,
}
