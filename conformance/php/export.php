<?php

declare(strict_types=1);

// Writes conformance/cases/<group>.json from the case definitions in cases/<group>.php. The definitions are
// PHP so that multi-line input stays readable; the JSON is what parity.toml refers to and what the ports
// read. Run by conformance/generate.sh; the output is byte for byte the same on every run.

require __DIR__ . '/vendor/autoload.php';

use OxbladeMinifyConformance\Json;

$target = dirname(__DIR__) . '/cases';
@mkdir($target, 0700, true);

/** Case inputs are byte strings: UTF-8 stays as it is, anything else becomes base64. */
$encode = function (mixed $value) use (&$encode): mixed {
    if (is_array($value)) {
        $keys = array_keys($value);

        return array_combine($keys, array_map($encode, $value));
    }

    return is_string($value) ? Json::string($value) : $value;
};

$groups = [];

foreach (glob(__DIR__ . '/cases/*.php') ?: [] as $file) {
    if (str_starts_with(basename($file), '_')) {
        continue;
    }
    $group = basename($file, '.php');
    $definition = (array) (require $file);
    $cases = [];

    foreach ($definition['cases'] as $case) {
        $id = $case['id'];
        $order = ['id', 'ability', 'guard', 'assert', 'policy', 'note'] + $case;
        $cases[$id] = $encode(array_intersect_key($order, $case));
    }

    $seen = [];

    foreach ($cases as $id => $_) {
        if (isset($seen[$id])) {
            fwrite(STDERR, "duplicate case id in {$group}: {$id}\n");
            exit(1);
        }
        $seen[$id] = true;
    }

    $groups[$group] = $encode(array_diff_key($definition, ['cases' => true]) + ['cases' => array_values($cases)]);
}

ksort($groups);

foreach ($groups as $group => $definition) {
    file_put_contents("{$target}/{$group}.json", Json::dump($definition));
    echo count($definition['cases']), " cases: {$group}\n";
}
