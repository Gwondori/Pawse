// src-tauri settings::model::dto 와 같은 모양이다.

export type FieldGroup = "start" | "body" | "move" | "rest" | "jump" | "mouse" | "social";

export type FieldUnit = "percent" | "seconds" | "minutes" | "points" | "bodyRatio" | "speed" | "acceleration" | "times" | "pets";

export interface FieldView {
    key: string;
    label: string;
    description: string;
    unit: FieldUnit;
    value: number;
    defaultValue: number;
    min: number;
    max: number;
    step: number;
    integer: boolean;
    /** 그림 길이에 맞춘 값이라 고칠 수 없다. */
    locked: boolean;
}

export interface GroupView {
    id: FieldGroup;
    label: string;
    fields: FieldView[];
}

export interface AutostartView {
    enabled: boolean;
    error: string | null;
    devBuild: boolean;
}

export interface SettingsView {
    autostart: AutostartView;
    groups: GroupView[];
    filePath: string;
    saveError: string | null;
}
