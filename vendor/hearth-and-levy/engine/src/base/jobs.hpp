// Spreads work over all cores. Two kinds share the threads: work that a frame waits for goes first,
// work that prepares something for later fills the gaps.
#pragma once
#include <atomic>
#include <condition_variable>
#include <deque>
#include <functional>
#include <future>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

namespace iso {

class Jobs {
 public:
  explicit Jobs(unsigned threads = std::max(2u, std::thread::hardware_concurrency()) - 1);
  ~Jobs();

  unsigned threads() const { return threads_; }

  // Runs work in the background. Errors come out of the future.
  template <typename Work>
  auto later(Work work) -> std::future<decltype(work())> {
    auto task = std::make_shared<std::packaged_task<decltype(work())()>>(std::move(work));
    auto result = task->get_future();
    push(background_, [task] { (*task)(); });
    return result;
  }

  // Runs work(0) to work(count - 1) on all threads, this one included, and returns when all are done.
  void each(size_t count, const std::function<void(size_t)>& work);

 private:
  using Task = std::function<void()>;
  void push(std::deque<Task>& queue, Task task);
  void run();

  std::mutex mutex_;
  std::condition_variable wake_;
  std::deque<Task> urgent_, background_;
  unsigned busy_ = 0;  // threads that work in the background
  bool ends_ = false;
  const unsigned threads_;
  std::vector<std::thread> workers_;
};

}  // namespace iso
