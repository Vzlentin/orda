```mermaid
flowchart LR
  pandas["pandas[excel], v1"] --> k[kernel runtime]
  arrow["pyarrow +122 MB"] --> k
  bq["google-cloud-bigquery, db-dtypes +60 MB"] --> k
  mpl["matplotlib +52 MB"] --> k
  arrow -.needed by.-> parquet[parquet in charge and sauve]
  arrow -.needed by.-> frames[BigQuery rows to a DataFrame]
```
