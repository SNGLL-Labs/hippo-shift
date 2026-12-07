<?php

namespace Tests\Feature;

use App\Models\Post;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class PostTest extends TestCase
{
    use RefreshDatabase;

    public function test_it_shows_a_published_post(): void
    {
        $user = User::factory()->create();
        $post = Post::factory()->for($user)->create([
            'title' => 'Hello',
            'published_at' => now(),
        ]);

        $this->getJson("/api/posts/{$post->id}")
            ->assertOk()
            ->assertJsonPath('title', 'Hello');
    }

    public function test_it_rejects_a_post_without_a_title(): void
    {
        $user = User::factory()->create();

        $this->actingAs($user)
            ->postJson('/api/posts', ['body' => 'Body', 'user_id' => $user->id])
            ->assertUnprocessable()
            ->assertJsonValidationErrors('title');
    }
}
