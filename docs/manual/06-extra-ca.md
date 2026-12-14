# Extra CA chain

Some clusters have an API server behind a corporate CA that the pod does not know. The tool can
trust additional CAs from a PEM file. They are added to the CA of the cluster and do not replace it.
The file can contain any number of certificates.

This is optional and turned off by default.

## Extra CA with Helm

```yaml
extraCA:
  enabled: true
  existingConfigMap: corporate-ca-bundle
  key: ca-bundle.pem
```

Instead of `existingConfigMap`, `bundle` takes the PEM text directly, and the chart creates the
ConfigMap.

## Extra CA with Kustomize

Include the component `extra-ca`. It mounts a ConfigMap named `extra-ca-bundle` with the key
`ca-bundle.pem`. Generate the ConfigMap in the same overlay from a file next to it, or create it in
the namespace beforehand:

```yaml
components:
  - ../../components/extra-ca

configMapGenerator:
  - name: extra-ca-bundle
    files:
      - ca-bundle.pem
    options:
      disableNameSuffixHash: true
```
