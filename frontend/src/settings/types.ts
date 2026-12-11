// Settings API types (GET/PATCH /api/v1/settings, POST /api/v1/settings/reset).
// Hand-written to match crates/kairox-api/src/settings.rs until schema.d.ts is
// regenerated (`npm run gen:api`); then these can become aliases of
// components['schemas']['SettingsView'] and friends.

export type SettingType = 'bool' | 'integer' | 'text' | 'path' | 'address' | 'choice' | 'list' | 'map'
export type SettingSource = 'default' | 'file' | 'ui' | 'env'

export interface SettingSection {
  id: string
  title: string
  help: string
}

export interface SettingChoice {
  value: string
  label: string
  help: string
}

export interface SettingEntry {
  key: string
  section: string
  label: string
  help: string
  type: SettingType
  min?: number
  max?: number
  options?: SettingChoice[]
  default: unknown
  default_text?: string
  unit?: string
  optional: boolean
  restart: boolean
  secret: boolean
  read_only: boolean
  env?: string
  placeholder?: string
  advanced: boolean
  value: unknown
  source: SettingSource
  modified: boolean
  is_set: boolean
  pending_restart: boolean
  file_value?: unknown
}

export interface SettingsView {
  sections: SettingSection[]
  settings: SettingEntry[]
  restart_required: boolean
  overrides_file: string
  config_file?: string | null
  applied?: string[]
}

/** A refused change: nothing was saved. */
export interface SettingsErrors {
  errors: string[]
  field_errors?: Record<string, string>
}
