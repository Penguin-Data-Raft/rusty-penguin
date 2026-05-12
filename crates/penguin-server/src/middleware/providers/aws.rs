//! AWS IAM authentication provider
//!
//! Validates AWS credentials using STS GetCallerIdentity.
//! Supports cross-account trust relationships.

use async_trait::async_trait;
use aws_credential_types::Credentials as AwsCredentials;
use aws_sdk_sts::Client as StsClient;

use super::super::auth_provider::{
    AuthError, AuthenticatedIdentity, CloudAuthProvider, Credentials,
    ProviderMetadata, ProviderType,
};

/// AWS IAM authentication provider
pub struct AwsIamProvider {
    region: String,
}

impl AwsIamProvider {
    pub async fn new(region: &str) -> Result<Self, AuthError> {
        Ok(Self {
            region: region.to_string(),
        })
    }

    /// Extract role name from ARN for display
    fn extract_role_name(arn: &str) -> String {
        // arn:aws:sts::123456789012:assumed-role/RoleName/session
        // arn:aws:iam::123456789012:role/RoleName
        // arn:aws:iam::123456789012:user/UserName
        if let Some(last_part) = arn.split(':').last() {
            if let Some(name) = last_part.split('/').nth(1) {
                return name.to_string();
            }
        }
        arn.to_string()
    }
}

#[async_trait]
impl CloudAuthProvider for AwsIamProvider {
    fn name(&self) -> &str {
        "aws_iam"
    }

    fn can_handle(&self, auth_type: &str) -> bool {
        matches!(
            auth_type.to_lowercase().as_str(),
            "aws" | "aws-iam" | "aws4-hmac-sha256"
        )
    }

    async fn authenticate(&self, credentials: &Credentials) -> Result<AuthenticatedIdentity, AuthError> {
        let (access_key_id, secret_access_key, session_token) = match credentials {
            Credentials::AwsCredentials {
                access_key_id,
                secret_access_key,
                session_token,
            } => (access_key_id, secret_access_key, session_token.as_deref()),
            _ => return Err(AuthError::InvalidCredentials),
        };

        // Create credentials from provided values
        let aws_creds = AwsCredentials::new(
            access_key_id,
            secret_access_key,
            session_token.map(String::from),
            None,
            "penguin-auth",
        );

        // Create a new STS client with the provided credentials
        let aws_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(self.region.clone()))
            .credentials_provider(aws_creds)
            .load()
            .await;

        let sts_client = StsClient::new(&aws_config);

        // Call GetCallerIdentity to validate credentials
        let identity = sts_client
            .get_caller_identity()
            .send()
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "STS GetCallerIdentity failed");
                AuthError::InvalidCredentials
            })?;

        let arn = identity
            .arn()
            .ok_or_else(|| AuthError::ProviderError("No ARN in STS response".to_string()))?
            .to_string();
        
        let account_id = identity
            .account()
            .ok_or_else(|| AuthError::ProviderError("No account in STS response".to_string()))?
            .to_string();

        tracing::info!(
            arn = %arn,
            account = %account_id,
            "AWS identity validated"
        );

        Ok(AuthenticatedIdentity {
            id: arn.clone(),
            name: Self::extract_role_name(&arn),
            provider: ProviderType::AwsIam,
            provider_metadata: ProviderMetadata::AwsIam {
                arn,
                account_id,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_role_name() {
        assert_eq!(
            AwsIamProvider::extract_role_name("arn:aws:sts::123456789012:assumed-role/DataEngineer/session123"),
            "DataEngineer"
        );
        assert_eq!(
            AwsIamProvider::extract_role_name("arn:aws:iam::123456789012:role/AdminRole"),
            "AdminRole"
        );
        assert_eq!(
            AwsIamProvider::extract_role_name("arn:aws:iam::123456789012:user/john.doe"),
            "john.doe"
        );
    }
}
