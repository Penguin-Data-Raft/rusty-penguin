//! Parquet file reading and writing utilities

use std::sync::Arc;

use arrow::record_batch::RecordBatch;
use arrow_schema::Schema as ArrowSchema;
use parquet::{
    arrow::{AsyncArrowWriter, ParquetRecordBatchStreamBuilder},
    file::properties::WriterProperties,
};
use penguin_core::{PenguinError, Result};
use tokio::io::AsyncWrite;

/// Parquet reader for Iceberg data files
pub struct ParquetReader {
    #[allow(dead_code)]
    schema: Arc<ArrowSchema>,
    projection: Option<Vec<usize>>,
    batch_size: Option<usize>,
    limit: Option<usize>,
}

impl ParquetReader {
    /// Create a new Parquet reader
    pub fn new(schema: Arc<ArrowSchema>) -> Self {
        Self {
            schema,
            projection: None,
            batch_size: None,
            limit: None,
        }
    }

    /// Create a Parquet reader with options (used by builder).
    pub fn with_options(
        schema: Arc<ArrowSchema>,
        projection: Option<Vec<usize>>,
        batch_size: Option<usize>,
        limit: Option<usize>,
    ) -> Self {
        Self {
            schema,
            projection,
            batch_size,
            limit,
        }
    }

    /// Get the configured projection.
    pub fn projection(&self) -> Option<&[usize]> {
        self.projection.as_deref()
    }

    /// Get the configured batch size.
    pub fn batch_size(&self) -> Option<usize> {
        self.batch_size
    }

    /// Get the configured limit.
    pub fn limit(&self) -> Option<usize> {
        self.limit
    }

    /// Read a Parquet file from bytes
    pub async fn read_batches(&self, data: bytes::Bytes) -> Result<Vec<RecordBatch>> {
        use std::io::Cursor;

        let cursor = Cursor::new(data);
        let reader = ParquetRecordBatchStreamBuilder::new(cursor)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to create Parquet reader: {}", e)))?
            .build()
            .map_err(|e| PenguinError::Storage(format!("Failed to build Parquet stream: {}", e)))?;

        use futures::StreamExt;
        let mut batches = Vec::new();
        let mut stream = reader;

        while let Some(batch_result) = stream.next().await {
            let batch = batch_result.map_err(|e| {
                PenguinError::Storage(format!("Failed to read record batch: {}", e))
            })?;
            batches.push(batch);
        }

        Ok(batches)
    }
}

/// Parquet writer for Iceberg data files
pub struct ParquetWriter<W: AsyncWrite + Unpin + Send> {
    writer: AsyncArrowWriter<W>,
}

impl<W: AsyncWrite + Unpin + Send> ParquetWriter<W> {
    /// Create a new Parquet writer
    pub fn new(writer: W, schema: Arc<ArrowSchema>) -> Result<Self> {
        let props = WriterProperties::builder().build();
        let arrow_writer = AsyncArrowWriter::try_new(writer, schema, Some(props)).map_err(|e| {
            PenguinError::Storage(format!("Failed to create Parquet writer: {}", e))
        })?;

        Ok(Self {
            writer: arrow_writer,
        })
    }

    /// Create a ParquetWriter from an existing AsyncArrowWriter (used by
    /// builder).
    pub fn from_arrow_writer(writer: AsyncArrowWriter<W>) -> Self {
        Self { writer }
    }

    /// Write a record batch
    pub async fn write_batch(&mut self, batch: &RecordBatch) -> Result<()> {
        self.writer
            .write(batch)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to write record batch: {}", e)))
    }

    /// Finalize and close the writer
    pub async fn close(self) -> Result<()> {
        self.writer
            .close()
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to close Parquet writer: {}", e)))?;
        Ok(())
    }
}
