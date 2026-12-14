{{/*
Chart name (truncated to 63 chars).
*/}}
{{- define "k8s-scale-app-rs.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{/*
Fully qualified app name.
*/}}
{{- define "k8s-scale-app-rs.fullname" -}}
{{- if .Values.fullnameOverride -}}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" -}}
{{- else -}}
{{- $name := default .Chart.Name .Values.nameOverride -}}
{{- if contains $name .Release.Name -}}
{{- .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- else -}}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" -}}
{{- end -}}
{{- end -}}
{{- end -}}

{{/*
Common labels.
*/}}
{{- define "k8s-scale-app-rs.labels" -}}
app.kubernetes.io/name: {{ include "k8s-scale-app-rs.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
{{- end -}}

{{/*
Selector labels of the vigil Deployment.
*/}}
{{- define "k8s-scale-app-rs.vigilSelectorLabels" -}}
app.kubernetes.io/name: {{ include "k8s-scale-app-rs.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/component: vigil
{{- end -}}

{{/*
Name of the target workload. target.deployment is the name before target.name existed.
*/}}
{{- define "k8s-scale-app-rs.targetName" -}}
{{ .Values.target.name | default .Values.target.deployment }}
{{- end -}}

{{/*
The kinds the jobs of this release act on, comma-separated, for RBAC.
*/}}
{{- define "k8s-scale-app-rs.targetKinds" -}}
{{- $kinds := list .Values.target.kind -}}
{{- if .Values.vigil.enabled -}}
{{- range $name, $job := .Values.vigil.jobs -}}
{{- $kinds = append $kinds ($job.kind | default $.Values.target.kind) -}}
{{- end -}}
{{- end -}}
{{- range $kinds -}}
{{- if not (has . (list "deployment" "statefulset")) -}}
{{- fail (printf "kind must be \"deployment\" or \"statefulset\", got %q" .) -}}
{{- end -}}
{{- end -}}
{{- $kinds | uniq | join "," -}}
{{- end -}}

{{/*
The schedules that Kubernetes accepts, but vigild and the tool do not.
Arguments: name of the value, schedule.
*/}}
{{- define "k8s-scale-app-rs.checkSchedule" -}}
{{- $name := index . 0 -}}
{{- $schedule := index . 1 -}}
{{- if hasPrefix "@every" $schedule -}}
{{- fail (printf "%s: @every is not supported, use a cron pattern such as \"*/5 * * * *\"" $name) -}}
{{- end -}}
{{- if regexMatch "(^|[ ,])[0-9]+/" $schedule -}}
{{- fail (printf "%s: a step needs a range, use \"5-59/15\" instead of \"5/15\"" $name) -}}
{{- end -}}
{{- end -}}

{{/*
The Lease of a job. Arguments: root context, name of the vigil job or "" for the CronJob.
*/}}
{{- define "k8s-scale-app-rs.leaseName" -}}
{{- $job := index . 1 -}}
{{- include "k8s-scale-app-rs.fullname" (index . 0) -}}
{{- if $job }}-{{ $job }}{{ end -}}
-runlock
{{- end -}}

{{/*
The names of all Leases of this release, as a JSON list.
*/}}
{{- define "k8s-scale-app-rs.leaseNames" -}}
{{- $names := list -}}
{{- if .Values.vigil.enabled -}}
{{- range $name := keys .Values.vigil.jobs | sortAlpha -}}
{{- $names = append $names (include "k8s-scale-app-rs.leaseName" (list $ $name)) -}}
{{- end -}}
{{- else -}}
{{- $names = append $names (include "k8s-scale-app-rs.leaseName" (list $ "")) -}}
{{- end -}}
{{- toJson $names -}}
{{- end -}}

{{/*
The variables of the run coordination that are the same for all jobs.
*/}}
{{- define "k8s-scale-app-rs.dedupeEnv" -}}
- name: POD_NAME
  valueFrom:
    fieldRef:
      fieldPath: metadata.name
- name: K8S_SCALE_DEDUPE_ANNOTATION_PREFIX
  value: {{ .Values.dedupe.annotationPrefix | quote }}
- name: K8S_SCALE_DEDUPE_CLAIM_TTL_SECONDS
  value: {{ .Values.dedupe.claimTtlSeconds | int | quote }}
- name: K8S_SCALE_DEDUPE_HISTORY_SIZE
  value: {{ .Values.dedupe.historySize | int | quote }}
- name: K8S_SCALE_DEDUPE_HTTP_WINDOW_SECONDS
  value: {{ .Values.dedupe.httpWindowSeconds | int | quote }}
{{- end -}}

{{/*
ServiceAccount name.
*/}}
{{- define "k8s-scale-app-rs.serviceAccountName" -}}
{{ .Values.serviceAccount.name }}
{{- end -}}

{{/*
Container image reference.
*/}}
{{- define "k8s-scale-app-rs.image" -}}
{{ .Values.image.repository }}:{{ .Values.image.tag | default .Chart.AppVersion }}
{{- end -}}

{{/*
Resolved name of the ConfigMap holding the extra CA bundle.
*/}}
{{- define "k8s-scale-app-rs.extraCAConfigMapName" -}}
{{- if .Values.extraCA.existingConfigMap -}}
{{- .Values.extraCA.existingConfigMap -}}
{{- else -}}
{{- printf "%s-extra-ca" (include "k8s-scale-app-rs.fullname" .) -}}
{{- end -}}
{{- end -}}
