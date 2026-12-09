<?php

declare(strict_types=1);

namespace OxbladeMinifyConformance;

use Fahlisaputra\Minify\Helpers\CSS;
use Fahlisaputra\Minify\Helpers\Javascript;
use Fahlisaputra\Minify\Middleware\MinifyCss;
use Fahlisaputra\Minify\Middleware\MinifyHtml;
use Fahlisaputra\Minify\Middleware\MinifyJavascript;
use Fahlisaputra\Minify\Middleware\Minifier;
use Illuminate\Config\Repository;
use Illuminate\Container\Container;
use Illuminate\Http\Request;
use Illuminate\Http\Response;

/** MinifyHtml::replace and removeComment are protected; this subclass opens them to the cases. */
final class RegexStage extends MinifyHtml
{
    public static function minify(string $html, bool $removeComments): string
    {
        $container = new Container();
        Container::setInstance($container);
        $container->instance('config', new Repository(['minify' => ['remove_comments' => $removeComments]]));

        $stage = new self;
        $reflection = new \ReflectionClass(Minifier::class);
        $state = $reflection->getProperty('state');
        $state->setAccessible(true);
        $state->setValue($stage, (object) [
            'dom' => null,
            'minifyCssHasBeenUsed' => false,
            'minifyJavascriptHasBeenUsed' => false,
        ]);

        return (string) $stage->replace($html);
    }
}

/** Runs one case of each group through the package. Every method returns the fixture fields of the case. */
final class Run
{
    public const STAGES = ['MinifyHtml', 'MinifyCss', 'MinifyJavascript'];

    public static function css(array $case): array
    {
        return ['php' => Json::string((new CSS)->replace(Json::bytes($case['css']),
            (bool) ($case['insert_semicolon'] ?? false)))];
    }

    public static function javascript(array $case): array
    {
        return ['php' => Json::string((new Javascript)->replace(Json::bytes($case['js']),
            (bool) ($case['insert_semicolon'] ?? false)))];
    }

    public static function html(array $case): array
    {
        return ['php' => Json::string(RegexStage::minify(Json::bytes($case['html']),
            (bool) ($case['remove_comments'] ?? true)))];
    }

    /** The middleware pipeline, as the kernel would run it: the last registered middleware answers first. */
    public static function document(array $case): array
    {
        $html = Json::bytes($case['html']);
        $config = array_replace_recursive(Boot::packageConfig(), ['obfuscate' => false], $case['config'] ?? []);

        if (($case['seed'] ?? null) !== null) {
            mt_srand((int) $case['seed']);
        }

        $container = new Container();
        Container::setInstance($container);
        $container->instance('config', new Repository(['minify' => $config]));
        Boot::forgetCachedConfig();

        $request = Request::create($case['path'] ?? '/', 'GET');
        $response = new Response($html);
        $next = fn () => $response;
        $chain = $next;

        foreach (array_reverse((array) ($case['stages'] ?? self::STAGES)) as $stage) {
            $class = ProbeServiceProvider::MIDDLEWARE[$stage];
            $inner = $chain;
            $chain = fn (Request $request) => (new $class)->handle($request, $inner);
        }

        try {
            $out = $chain($request);
        } catch (\Throwable $error) {
            // a case that says `throws` records what the package throws; any other case fails
            if (! ($case['throws'] ?? false)) {
                throw $error;
            }

            return ['error' => get_class($error) . ': ' . $error->getMessage(), 'dom_stable' => self::roundTrip($html) === $html];
        }

        return [
            'php' => Json::string((string) $out->getContent()),
            'dom_stable' => self::roundTrip($html) === $html,
        ];
    }

    public static function http(array $case): array
    {
        $method = $case['method'] ?? 'GET';
        $uri = $case['uri'] ?? '/probe';

        $base = Workdir::application($case);
        Boot::$plan = $case;
        Boot::$plan['base_path'] = $base;
        $with = self::result(Boot::request(Boot::app($base, $case['config'] ?? []), $method, $uri));

        // The same answer without the middleware: tells a port that renders its own error pages and
        // redirects whether the middleware left the body alone.
        Boot::$plan['middleware'] = [];
        Boot::$plan['web_group'] = false;
        $without = self::result(Boot::request(Boot::app($base, $case['config'] ?? []), $method, $uri));

        return $with + ['changed' => $with['body'] !== $without['body']];
    }

    public static function assets(array $case, array $tree): array
    {
        $base = Workdir::application($case, $tree);
        Boot::$plan = ['base_path' => $base];
        $app = Boot::app($base, $case['config'] ?? []);

        // `runtime_config` changes the configuration after the provider registered the route.
        foreach ((array) ($case['runtime_config'] ?? []) as $key => $value) {
            $app['config']->set('minify.' . $key, $value);
        }

        if (($case['seed'] ?? null) !== null) {
            mt_srand((int) $case['seed']);
        }

        return self::result(Boot::request($app, $case['method'] ?? 'GET', $case['uri']));
    }

    public static function helper(array $case, array $tree): array
    {
        $base = Workdir::application($case, $tree);
        Boot::$plan = ['base_path' => $base];
        Boot::app($base, $case['config'] ?? []);

        try {
            return ['url' => minify(Json::bytes($case['file']))];
        } catch (\Throwable $error) {
            return ['error' => get_class($error) . ': ' . $error->getMessage()];
        }
    }

    /** Status, the compared headers, and the body (streamed bodies are captured, file bodies are read). */
    private static function result(\Symfony\Component\HttpFoundation\Response $response): array
    {
        $body = match (true) {
            $response instanceof \Symfony\Component\HttpFoundation\BinaryFileResponse => $response->getFile()->getContent(),
            $response instanceof \Symfony\Component\HttpFoundation\StreamedResponse => self::capture($response),
            default => $response->getContent(),
        };

        return [
            'status' => $response->getStatusCode(),
            'headers' => Json::responseHeaders($response),
            'body' => Json::string((string) $body),
        ];
    }

    /** What a streamed response sends, without sending it to the client. */
    private static function capture(\Symfony\Component\HttpFoundation\StreamedResponse $response): string
    {
        ob_start();
        $response->sendContent();

        return (string) ob_get_clean();
    }

    /** What DOMDocument makes of a document: the package's own round trip. */
    private static function roundTrip(string $html): string
    {
        if (trim($html) === '') {
            return $html;
        }

        $dom = new \DOMDocument();
        @$dom->loadHTML($html, LIBXML_HTML_NODEFDTD | LIBXML_SCHEMA_CREATE);

        return (string) $dom->saveHtml();
    }
}
