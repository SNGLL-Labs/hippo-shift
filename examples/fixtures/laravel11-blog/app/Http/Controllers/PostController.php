<?php

namespace App\Http\Controllers;

use App\Http\Requests\StorePostRequest;
use App\Models\Post;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class PostController extends Controller
{
    public function index(Request $request): JsonResponse
    {
        $posts = Post::query()
            ->whereNotNull('published_at')
            ->orderByDesc('published_at')
            ->paginate(15);

        return response()->json($posts);
    }

    public function show(Post $post): JsonResponse
    {
        return response()->json($post->load('user'));
    }

    public function store(StorePostRequest $request): JsonResponse
    {
        $post = Post::create($request->validated());

        return response()->json($post, 201);
    }
}
