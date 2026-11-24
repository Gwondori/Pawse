import { TextInput, type TextInputProps } from "@mantine/core";

interface PetNameInputProps extends TextInputProps {
    // 이름의 최대 길이. 저장할 때 Rust가 다시 검사한다.
    maxChars: number;
}

// 한글 조합을 확정하는 Enter가 이름 저장까지 실행하지 않게 한다. WebKit의 조합 키 코드도 함께 본다.
export default function PetNameInput({ maxChars, ...props }: PetNameInputProps) {
    return (
        <TextInput
            label="펫 이름"
            description={`${maxChars}자까지 쓸 수 있다.`}
            {...props}
            onKeyDown={(event) => {
                if (event.key === "Enter" && (event.nativeEvent.isComposing || event.keyCode === 229)) {
                    event.preventDefault();
                }
            }}
        />
    );
}
