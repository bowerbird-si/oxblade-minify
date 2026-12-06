<?php

declare(strict_types=1);

namespace OxbladeMinifyConformance;

use Fahlisaputra\Minify\Middleware\Minifier;
use Fahlisaputra\Minify\Middleware\MinifyCss;
use Fahlisaputra\Minify\Middleware\MinifyHtml;
use Fahlisaputra\Minify\Middleware\MinifyJavascript;
use Fahlisaputra\Minify\MinifyServiceProvider;
use Illuminate\Contracts\Http\Kernel as HttpKernel;
use Illuminate\Foundation\Application;
use Illuminate\Http\Request;
use Orchestra\Testbench\Concerns\CreatesApplication;
use Symfony\Component\HttpFoundation\Response;

/**
 * Boots a Laravel application around the package, one per case, the way a Laravel application uses it:
 * the package's service provider registers the configuration and the asset route, and a probe provider
 * adds the canned routes of the HTTP cases.
 */
final class Boot
{
    use CreatesApplication {
        resolveApplicationConfiguration as private loadConfiguration;
    }

    /** The HTTP case in progress; the probe routes read their answer from here. */
    public static array $plan = [];

    /** The settings under `minify` of the application being created. */
    private static array $config = [];

    public function __construct(private readonly string $basePath) {}

    /** The package's configuration file with PHP's defaults, as mergeConfigFrom reads it. */
    public static function packageConfig(): array
    {
        return require dirname(__DIR__) . '/vendor/fahlisaputra/laravel-minify/config/minify.php';
    }

    /**
     * PHP caches `enabled` and `ignore` in static properties, which survive every application in this
     * process. A case must not see the previous case's values.
     */
    public static function forgetCachedConfig(): void
    {
        $minifier = new \ReflectionClass(Minifier::class);

        foreach (['isEnable', 'ignore'] as $name) {
            $property = $minifier->getProperty($name);
            $property->setAccessible(true);

            foreach ([Minifier::class, MinifyHtml::class, MinifyCss::class, MinifyJavascript::class] as $class) {
                $property->setValue($class, null);
            }
        }
    }

    protected function getApplicationBasePath()
    {
        return $this->basePath;
    }

    /** No bootstrap/app.php: the default application, on the case's base path. */
    protected function getApplicationBootstrapFile(string $filename): string|false
    {
        return false;
    }

    public function ignorePackageDiscoveriesFrom()
    {
        return ['*'];
    }

    protected function getPackageProviders($app)
    {
        return [MinifyServiceProvider::class, ProbeServiceProvider::class];
    }

    /**
     * `defineEnvironment()` runs for a PHPUnit test case only. This runs while the configuration loads,
     * before any provider registers or boots, which is when the package reads its settings.
     */
    protected function resolveApplicationConfiguration($app)
    {
        $this->loadConfiguration($app);

        $app['config']->set([
            'app.url' => 'http://localhost',
            'app.debug' => false,
            'app.key' => 'base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
            'view.compiled' => $this->basePath . '/storage/framework/views',
            'minify' => array_replace_recursive(self::packageConfig(), self::$plan['config'] ?? [], self::$config),
        ]);
    }

    /** A booted application whose base path is the given directory, with the package's defaults under `minify`. */
    public static function app(string $basePath, array $config = []): Application
    {
        self::forgetCachedConfig();
        self::$config = $config;
        \Illuminate\Container\Container::setInstance(null);

        $app = (new self($basePath))->createApplication();
        $app->make(HttpKernel::class)->bootstrap();

        return $app;
    }

    /** Sends a request through the HTTP kernel. */
    public static function request(Application $app, string $method, string $uri): Response
    {
        self::forgetCachedConfig();
        $kernel = $app->make(HttpKernel::class);
        $request = Request::create($uri, $method);
        $response = $kernel->handle($request);
        $kernel->terminate($request, $response);

        return $response;
    }
}
