import type { PetSpecies } from "./overlay";

export interface FamilyMemberView {
    id: number;
    name: string;
    species: PetSpecies;
    present: boolean;
    departing: boolean;
}

export interface FamilyView {
    members: FamilyMemberView[];
    filePath: string;
    loadError: string | null;
    // 이름의 최대 길이(유니코드 문자 수). Rust pet::model::family::MAX_NAME_CHARS 값을 받는다.
    maxNameChars: number;
}

export interface PetNameView {
    name: string | null;
    familyId: number | null;
    species: PetSpecies;
    maxNameChars: number;
}

export const SPECIES_LABELS: Record<PetSpecies, string> = { rabbit: "토끼", maltese: "말티즈" };
