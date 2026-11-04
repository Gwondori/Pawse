import { useEffect, useRef, useState } from "react";
import { Badge, Button, Group, NumberInput, Stack, Text } from "@mantine/core";

import type { FieldView } from "../../types/settings";
import { displayDecimals, formatValue, fromDisplay, isChanged, toDisplay, unitSuffix } from "../../lib/settings/fieldFormat";

// 입력을 멈추고 이만큼 지나면 값을 보낸다. 칸을 벗어나면 바로 보낸다.
const SEND_DELAY_MS = 400;

interface FieldInputProps {
    field: FieldView;
    /** 값을 보낸다. 받을 수 없는 값이면 이유를 반환한다. */
    onUpdate: (key: string, value: number) => Promise<string | null>;
    /** 기본값으로 되돌린다. 되돌릴 수 없으면 이유를 반환한다. */
    onReset: (keys: string[]) => Promise<string | null>;
}

export default function FieldInput({ field, onUpdate, onReset }: FieldInputProps) {
    const [input, setInput] = useState<number | string>(() => toDisplay(field, field.value));
    const [error, setError] = useState<string | null>(null);
    const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
    // 아직 보내지 않은 입력란 값.
    const pending = useRef<number | null>(null);

    // 기본값으로 되돌리기처럼 다른 곳에서 값이 바뀌면 입력란도 따라간다. 입력 중인 값은 덮어쓰지 않는다.
    useEffect(() => {
        if (pending.current === null) {
            setInput(toDisplay(field, field.value));
        }
    }, [field.value, field.unit, field.step]);

    const flush = () => {
        if (timer.current !== null) {
            clearTimeout(timer.current);
            timer.current = null;
        }
        const display = pending.current;
        if (display === null) {
            return;
        }
        pending.current = null;
        onUpdate(field.key, fromDisplay(field, display)).then(setError);
    };

    // 창을 닫을 때 남은 입력을 보낸다.
    const flushRef = useRef(flush);
    flushRef.current = flush;
    useEffect(() => () => flushRef.current(), []);

    const handleChange = (value: number | string) => {
        setInput(value);
        // 빈칸이나 "1."처럼 아직 숫자가 아닌 입력은 보내지 않는다.
        if (typeof value !== "number") {
            return;
        }
        pending.current = value;
        if (timer.current !== null) {
            clearTimeout(timer.current);
        }
        timer.current = setTimeout(flush, SEND_DELAY_MS);
    };

    const handleReset = () => {
        pending.current = null;
        onReset([field.key]).then(setError);
    };

    const suffix = unitSuffix(field.unit);
    const label = (
        <Group gap={6} component="span">
            <span>{field.label}</span>
            {field.locked && (
                <Badge size="xs" variant="light" color="gray">
                    그림에 맞춘 값
                </Badge>
            )}
        </Group>
    );

    return (
        <Stack gap={4}>
            <NumberInput
                label={label}
                description={field.description}
                value={input}
                onChange={handleChange}
                onBlur={flush}
                min={toDisplay(field, field.min)}
                max={toDisplay(field, field.max)}
                step={toDisplay(field, field.step)}
                decimalScale={displayDecimals(field)}
                allowDecimal={!field.integer}
                allowNegative={field.min < 0}
                suffix={field.unit === "percent" ? suffix : ` ${suffix}`}
                disabled={field.locked}
                error={error}
            />
            <Group justify="space-between" gap="xs">
                <Text size="xs" c="dimmed">
                    기본값 {formatValue(field, field.defaultValue)}
                </Text>
                {!field.locked && isChanged(field) && (
                    <Button size="compact-xs" variant="subtle" onClick={handleReset}>
                        기본값으로
                    </Button>
                )}
            </Group>
        </Stack>
    );
}
