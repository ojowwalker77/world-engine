#include "base/jobs.hpp"

#include <exception>

namespace iso {

Jobs::Jobs(unsigned threads) : threads_(threads) {
  for (unsigned i = 0; i < threads; i++) workers_.emplace_back([this] { run(); });
}

Jobs::~Jobs() {
  {
    std::lock_guard lock(mutex_);
    ends_ = true;
    background_.clear();
  }
  wake_.notify_all();
  for (auto& worker : workers_) worker.join();
}

void Jobs::push(std::deque<Task>& queue, Task task) {
  {
    std::lock_guard lock(mutex_);
    queue.push_back(std::move(task));
  }
  wake_.notify_one();
}

void Jobs::run() {
  // Some threads always stay free for what a frame waits for.
  const unsigned most = std::max(1u, threads() * 3 / 4);
  std::unique_lock lock(mutex_);
  for (;;) {
    wake_.wait(lock, [&] { return ends_ || !urgent_.empty() || (!background_.empty() && busy_ < most); });
    if (ends_ && urgent_.empty()) return;
    const bool isUrgent = !urgent_.empty();
    auto& queue = isUrgent ? urgent_ : background_;
    Task task = std::move(queue.front());
    queue.pop_front();
    busy_ += !isUrgent;
    lock.unlock();
    task();
    task = nullptr;
    lock.lock();
    if (!isUrgent) {
      busy_--;
      wake_.notify_one();
    }
  }
}

void Jobs::each(size_t count, const std::function<void(size_t)>& work) {
  if (count == 0) return;
  struct Shared {
    std::atomic<size_t> next = 0, done = 0;
    std::mutex mutex;
    std::condition_variable finished;
    std::exception_ptr error;
  };
  auto shared = std::make_shared<Shared>();
  // Everyone takes the next number until none is left. Helpers that come too late find nothing to do.
  auto help = [shared, count, &work] {
    for (size_t i; (i = shared->next++) < count;) {
      try {
        work(i);
      } catch (...) {
        std::lock_guard lock(shared->mutex);
        if (!shared->error) shared->error = std::current_exception();
      }
      if (++shared->done == count) {
        std::lock_guard lock(shared->mutex);
        shared->finished.notify_all();
      }
    }
  };
  const size_t helpers = std::min<size_t>(workers_.size(), count - 1);
  for (size_t i = 0; i < helpers; i++) push(urgent_, help);
  help();
  std::unique_lock lock(shared->mutex);
  shared->finished.wait(lock, [&] { return shared->done == count; });
  if (shared->error) std::rethrow_exception(shared->error);
}

}  // namespace iso
